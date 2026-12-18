//! F43: Human-in-the-Loop 로컬 MCP(stdio) 클라이언트
//! - JSON-RPC 2.0 줄바꿈 구분(NDJSON) 프레이밍: `initialize` → `notifications/initialized` → `tools/list` / `tools/call`
//! - Windows `CREATE_NO_WINDOW`, 호출당 30초 타임아웃(초과 시 kill + wait), 출력 8,000자 상한
//! - 4종 구조화 진단(`command_not_found`·`spawn_failed`·`timeout`·`protocol_error`) + `unknown`
//! - `McpWaitGate`(Mutex + Condvar): 모든 `tools/call` 직전 사용자 승인 필수, `cancel_pending_wait`로 즉시 깨워 데드락 방지
//! - 실행 중인 자식 프로세스 풀(`ACTIVE_MCP_SERVERS`)은 `restart_mcp_server`·앱 종료(`shutdown_all`) 시 kill + wait로 회수

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::settings::{self, McpServerConfigInput, SettingsState, StoredMcpServerConfig};

/// 호출당 응답 대기 상한 (30초)
pub(crate) const MCP_CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// 툴 출력 최대 문자 수 (8,000자)
pub(crate) const MAX_TOOL_OUTPUT_CHARS: usize = 8_000;
/// 사용자 승인/시크릿 결정 최대 대기 (초과 시 거절/취소로 안전 종료)
pub(crate) const MCP_DECISION_TIMEOUT: Duration = Duration::from_secs(600);
/// stdout 한 줄 최대 바이트 (비정상 서버의 메모리 폭주 방지)
const MAX_LINE_BYTES: u64 = 8 * 1024 * 1024;
/// Windows 콘솔 창 미표시 플래그
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// MCP 프로토콜 버전 (stdio 클라이언트 핸드셰이크)
const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// 도구 호출 브리지 여는/닫는 태그 (5종 프로바이더 공통 구조화 프로토콜)
pub(crate) const TOOL_CALL_OPEN: &str = "<wobble_tool_call>";
pub(crate) const TOOL_CALL_CLOSE: &str = "</wobble_tool_call>";

// ===================================================================
// 공개 DTO
// ===================================================================

/// UI 표시용 도구 정보
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
}

/// 서버 테스트·재시작 진단 결과
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct McpServerTestResult {
    pub ok: bool,
    /// "ok" | "command_not_found" | "spawn_failed" | "timeout" | "protocol_error" | "unknown"
    pub diagnosis_kind: String,
    /// i18n 키 (예: "mcp_hint_command_not_found")
    pub hint_key: String,
    pub detail: String,
    pub tools: Vec<McpToolInfo>,
    pub latency_ms: u64,
}

/// 내부용 도구 스펙 (입력 스키마 포함 — 프롬프트 주입용)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct McpToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// 구조화 진단 실패
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct McpFailure {
    pub kind: &'static str,
    pub detail: String,
}

impl McpFailure {
    fn new(kind: &'static str, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// 사용자 노출용 오류 문자열 (`E26:<kind>: 상세`)
    pub(crate) fn to_error(&self) -> String {
        format!("E26:{}: {}", self.kind, self.detail)
    }
}

fn result_from(outcome: Result<Vec<McpToolSpec>, McpFailure>, started: Instant) -> McpServerTestResult {
    let latency_ms = started.elapsed().as_millis() as u64;
    match outcome {
        Ok(tools) => McpServerTestResult {
            ok: true,
            diagnosis_kind: "ok".into(),
            hint_key: "mcp_hint_ok".into(),
            detail: String::new(),
            tools: tools
                .into_iter()
                .map(|t| McpToolInfo {
                    name: t.name,
                    description: t.description,
                })
                .collect(),
            latency_ms,
        },
        Err(f) => McpServerTestResult {
            ok: false,
            diagnosis_kind: f.kind.into(),
            hint_key: format!("mcp_hint_{}", f.kind),
            detail: f.detail,
            tools: Vec::new(),
            latency_ms,
        },
    }
}

// ===================================================================
// stdio 연결
// ===================================================================

/// 요청/응답 입출력 상태 (호출 중에만 잠금)
struct McpIo {
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: u64,
}

/// 실행 중인 MCP 서버 연결 1건
pub(crate) struct McpConnection {
    /// 자식 프로세스 (kill/try_wait 전용 짧은 잠금 — 호출 중에도 종료 가능)
    child: Mutex<Child>,
    io: Mutex<McpIo>,
    stderr_tail: Arc<Mutex<String>>,
    tools: Vec<McpToolSpec>,
    fingerprint: u64,
}

impl McpConnection {
    /// 자식 프로세스를 강제 종료하고 회수한다. (중복 호출 안전)
    fn kill(&self) {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }

    fn is_alive(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        matches!(child.try_wait(), Ok(None))
    }

    fn stderr_hint(&self) -> String {
        let tail = self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner());
        let t = tail.trim();
        if t.is_empty() {
            String::new()
        } else {
            format!(" (stderr: {})", t.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect::<String>())
        }
    }

    /// 알림(응답 없음)을 보낸다.
    fn notify(&self, method: &str, params: Value) -> Result<(), McpFailure> {
        let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
        let msg = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        write_line(&mut io.stdin, &msg)
    }

    /// JSON-RPC 요청을 보내고 같은 id의 응답을 기다린다. (타임아웃 시 kill + wait 후 `timeout`)
    fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, McpFailure> {
        let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
        io.next_id += 1;
        let id = io.next_id;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(f) = write_line(&mut io.stdin, &msg) {
            return Err(McpFailure::new(f.kind, format!("{}{}", f.detail, self.stderr_hint())));
        }
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
                return Err(McpFailure::new("unknown", "요청이 취소되었습니다."));
            }
            let now = Instant::now();
            if now >= deadline {
                drop(io);
                self.kill();
                return Err(McpFailure::new("timeout", "MCP 서버 응답 시간이 초과되었습니다."));
            }
            let slice = (deadline - now).min(Duration::from_millis(200));
            match io.rx.recv_timeout(slice) {
                Ok(line) => {
                    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                        continue; // 로그 등 비JSON 줄은 무시
                    };
                    if v.get("id").and_then(Value::as_u64) != Some(id) {
                        continue; // 알림·서버 요청·지난 응답 무시
                    }
                    if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
                        let m = err["message"].as_str().unwrap_or("").to_string();
                        return Err(McpFailure::new(
                            "protocol_error",
                            format!("MCP 서버가 오류를 반환했습니다: {m}"),
                        ));
                    }
                    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(McpFailure::new(
                        "protocol_error",
                        format!("MCP 서버와의 연결이 끊어졌습니다.{}", self.stderr_hint()),
                    ));
                }
            }
        }
    }
}

impl Drop for McpConnection {
    fn drop(&mut self) {
        self.kill();
    }
}

fn write_line(stdin: &mut ChildStdin, msg: &Value) -> Result<(), McpFailure> {
    let mut line = msg.to_string();
    line.push('\n');
    stdin
        .write_all(line.as_bytes())
        .and_then(|_| stdin.flush())
        .map_err(|e| McpFailure::new("protocol_error", format!("MCP 서버와의 연결이 끊어졌습니다: {e}")))
}

/// 설정 지문 (명령·인자·작업 폴더·환경변수가 바뀌면 풀 연결을 새로 띄운다)
fn fingerprint(cfg: &StoredMcpServerConfig) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    cfg.command.hash(&mut h);
    cfg.args.hash(&mut h);
    cfg.cwd.hash(&mut h);
    for e in &cfg.env {
        e.key.hash(&mut h);
        e.value.hash(&mut h);
    }
    h.finish()
}

/// 자식 프로세스를 띄운다. (NotFound → `command_not_found`, 그 외 → `spawn_failed`)
fn spawn_process(cfg: &StoredMcpServerConfig) -> Result<McpConnection, McpFailure> {
    let mut cmd = Command::new(cfg.command.trim());
    cmd.args(&cfg.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cfg.cwd.as_deref().filter(|c| !c.trim().is_empty()) {
        cmd.current_dir(cwd.trim());
    }
    for e in &cfg.env {
        if !e.key.trim().is_empty() {
            cmd.env(e.key.trim(), &e.value);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            McpFailure::new("command_not_found", format!("{}: {e}", cfg.command.trim()))
        } else {
            McpFailure::new("spawn_failed", format!("MCP 서버 프로세스를 시작할 수 없습니다: {e}"))
        }
    })?;
    let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(McpFailure::new("spawn_failed", "MCP 서버 프로세스를 시작할 수 없습니다."));
    };
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut buf = Vec::new();
            match reader.by_ref().take(MAX_LINE_BYTES).read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if buf.last() != Some(&b'\n') && buf.len() as u64 >= MAX_LINE_BYTES {
                        // 상한 초과 줄은 개행까지 버린다
                        let mut sink = Vec::new();
                        if reader.read_until(b'\n', &mut sink).unwrap_or(0) == 0 {
                            break;
                        }
                        continue;
                    }
                    if tx.send(String::from_utf8_lossy(&buf).into_owned()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let stderr_tail = Arc::new(Mutex::new(String::new()));
    {
        let tail = stderr_tail.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                t.push_str(&line);
                t.push('\n');
                if t.len() > 4096 {
                    let cut = t.len() - 2048;
                    let idx = (cut..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(t.len());
                    t.drain(..idx);
                }
            }
        });
    }
    Ok(McpConnection {
        child: Mutex::new(child),
        io: Mutex::new(McpIo { stdin, rx, next_id: 0 }),
        stderr_tail,
        tools: Vec::new(),
        fingerprint: fingerprint(cfg),
    })
}

/// `tools/list` 결과를 파싱한다.
pub(crate) fn parse_tools_list(result: &Value) -> Result<Vec<McpToolSpec>, McpFailure> {
    let Some(arr) = result.get("tools").and_then(Value::as_array) else {
        return Err(McpFailure::new("protocol_error", "MCP 서버 응답 형식이 올바르지 않습니다."));
    };
    Ok(arr
        .iter()
        .filter_map(|t| {
            let name = t.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some(McpToolSpec {
                name,
                description: t
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(400)
                    .collect(),
                input_schema: t.get("inputSchema").cloned().unwrap_or(Value::Null),
            })
        })
        .collect())
}

/// 프로세스 실행 → initialize → initialized 알림 → tools/list 까지 수행한다.
/// `cancel`이 주어지면 스트림 취소 시 최대 30초×2 대기 없이 즉시 중단한다 (워커가 STREAM_SERIAL을 오래 쥐지 않도록).
fn connect(cfg: &StoredMcpServerConfig, cancel: Option<&AtomicBool>) -> Result<McpConnection, McpFailure> {
    let mut conn = spawn_process(cfg)?;
    let init = conn.request(
        "initialize",
        json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Wobble", "version": env!("CARGO_PKG_VERSION") },
        }),
        MCP_CALL_TIMEOUT,
        cancel,
    )?;
    if !init.is_object() {
        return Err(McpFailure::new("protocol_error", "MCP 서버 응답 형식이 올바르지 않습니다."));
    }
    conn.notify("notifications/initialized", json!({}))?;
    let list = conn.request("tools/list", json!({}), MCP_CALL_TIMEOUT, cancel)?;
    conn.tools = parse_tools_list(&list)?;
    Ok(conn)
}

/// 실행 중인 MCP 서버 풀 (server_id → 연결)
static ACTIVE_MCP_SERVERS: LazyLock<Mutex<HashMap<String, Arc<McpConnection>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 풀에서 살아 있는 연결을 찾고, 없거나 설정이 바뀌었으면 새로 연결한다.
pub(crate) fn ensure_connected(
    cfg: &StoredMcpServerConfig,
    cancel: Option<&AtomicBool>,
) -> Result<Arc<McpConnection>, McpFailure> {
    let fp = fingerprint(cfg);
    if let Some(existing) = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&cfg.id)
        .cloned()
    {
        if existing.fingerprint == fp && existing.is_alive() {
            return Ok(existing);
        }
    }
    let conn = Arc::new(connect(cfg, cancel)?);
    let old = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(cfg.id.clone(), conn.clone());
    if let Some(old) = old {
        old.kill();
    }
    Ok(conn)
}

/// 풀에 넣지 않는 임시 연결로 서버를 진단한다. (`[툴 목록 테스트]`)
pub(crate) fn test_server(cfg: &StoredMcpServerConfig) -> McpServerTestResult {
    let started = Instant::now();
    let outcome = connect(cfg, None).map(|conn| {
        let tools = conn.tools.clone();
        conn.kill();
        tools
    });
    result_from(outcome, started)
}

/// 풀의 기존 프로세스를 강제 종료한 뒤 재연결한다. (앱 재시작 없는 복구)
pub(crate) fn restart_server(cfg: &StoredMcpServerConfig) -> McpServerTestResult {
    let started = Instant::now();
    if let Some(old) = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&cfg.id)
    {
        old.kill();
    }
    let outcome = connect(cfg, None).map(|conn| {
        let tools = conn.tools.clone();
        ACTIVE_MCP_SERVERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cfg.id.clone(), Arc::new(conn));
        tools
    });
    result_from(outcome, started)
}

/// 서버의 도구 목록을 반환한다. (필요 시 연결)
pub(crate) fn list_tools(
    cfg: &StoredMcpServerConfig,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<McpToolSpec>, McpFailure> {
    ensure_connected(cfg, cancel).map(|c| c.tools.clone())
}

/// 도구 실행 결과
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ToolCallOutput {
    /// 8,000자 절단 텍스트
    pub text: String,
    /// 서버가 `isError: true`로 응답했는지
    pub is_error: bool,
}

/// `tools/call` 결과(content 배열)를 텍스트로 합치고 8,000자로 자른다.
pub(crate) fn parse_tool_call_result(result: &Value) -> ToolCallOutput {
    let mut parts: Vec<String> = Vec::new();
    if let Some(items) = result.get("content").and_then(Value::as_array) {
        for item in items {
            match item.get("type").and_then(Value::as_str).unwrap_or("") {
                "text" => parts.push(item.get("text").and_then(Value::as_str).unwrap_or("").to_string()),
                "resource" => {
                    let r = &item["resource"];
                    parts.push(r.get("text").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
                        format!("[resource: {}]", r.get("uri").and_then(Value::as_str).unwrap_or(""))
                    }));
                }
                other => parts.push(format!("[{other}]")),
            }
        }
    } else if !result.is_null() {
        parts.push(result.to_string());
    }
    let joined = parts.join("\n");
    ToolCallOutput {
        text: truncate_chars(&joined, MAX_TOOL_OUTPUT_CHARS),
        is_error: result.get("isError").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// 문자 단위(UTF-8 안전)로 자른다.
pub(crate) fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// 승인된 도구를 실행한다. (30초 타임아웃, 취소 플래그 감시)
pub(crate) fn call_tool(
    cfg: &StoredMcpServerConfig,
    tool: &str,
    arguments: &Value,
    cancel: &AtomicBool,
) -> Result<ToolCallOutput, McpFailure> {
    let conn = ensure_connected(cfg, Some(cancel))?;
    let args = if arguments.is_object() { arguments.clone() } else { json!({}) };
    let result = conn.request(
        "tools/call",
        json!({ "name": tool, "arguments": args }),
        MCP_CALL_TIMEOUT,
        Some(cancel),
    )?;
    Ok(parse_tool_call_result(&result))
}

/// 앱 종료 시 실행 중인 모든 MCP 자식 프로세스를 kill + wait로 회수한다. (고아 프로세스 0건)
pub fn shutdown_all() {
    let drained: Vec<Arc<McpConnection>> = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .map(|(_, c)| c)
        .collect();
    for conn in drained {
        conn.kill();
    }
    // 대기 중인 승인 게이트도 깨워 워커 스레드를 정리한다
    if let Some(gate) = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        gate.resolve(McpGateState::Cancelled);
    }
}

// ===================================================================
// Human-in-the-Loop 대기 게이트
// ===================================================================

/// 게이트 상태
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum McpGateState {
    Waiting,
    Approved,
    Rejected,
    /// "mask" | "raw" | "cancel"
    SecretDecision(String),
    Cancelled,
}

/// 게이트 종류 (승인 카드 / 시크릿 확인 바)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GateKind {
    Approval,
    Secret,
}

/// 사용자 응답 1건을 기다리는 동기화 게이트
pub(crate) struct McpWaitGate {
    request_id: String,
    call_id: String,
    kind: GateKind,
    state: Mutex<McpGateState>,
    cvar: Condvar,
}

impl McpWaitGate {
    /// 대기 상태일 때만 결과를 채우고 대기 스레드를 깨운다. (true = 반영됨)
    fn resolve(&self, next: McpGateState) -> bool {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if *st != McpGateState::Waiting {
            return false;
        }
        *st = next;
        self.cvar.notify_all();
        true
    }

    /// 사용자 응답·취소·최대 대기 초과 중 먼저 오는 결과를 반환한다.
    /// 200ms마다 깨어나 스트림 취소 플래그도 병행 확인하므로 어떤 경우에도 데드락이 없다.
    pub(crate) fn wait(&self, cancelled: &AtomicBool, max_wait: Duration) -> McpGateState {
        let started = Instant::now();
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if *st != McpGateState::Waiting {
                return st.clone();
            }
            if cancelled.load(Ordering::SeqCst) {
                *st = McpGateState::Cancelled;
                return st.clone();
            }
            if started.elapsed() >= max_wait {
                // 무응답은 실행하지 않는 쪽(거절/취소)으로 안전 종료
                *st = match self.kind {
                    GateKind::Approval => McpGateState::Rejected,
                    GateKind::Secret => McpGateState::SecretDecision("cancel".into()),
                };
                return st.clone();
            }
            let (guard, _) = self
                .cvar
                .wait_timeout(st, Duration::from_millis(200))
                .unwrap_or_else(|e| e.into_inner());
            st = guard;
        }
    }
}

/// 현재 대기 중인 게이트 (동시 1스트림이므로 1슬롯)
static PENDING_MCP_GATE: Mutex<Option<Arc<McpWaitGate>>> = Mutex::new(None);

/// 새 게이트를 연다. 기존 게이트가 남아 있으면 취소로 깨운 뒤 교체한다.
pub(crate) fn open_gate(request_id: &str, call_id: &str, kind: GateKind) -> Arc<McpWaitGate> {
    let gate = Arc::new(McpWaitGate {
        request_id: request_id.to_string(),
        call_id: call_id.to_string(),
        kind,
        state: Mutex::new(McpGateState::Waiting),
        cvar: Condvar::new(),
    });
    let mut slot = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = slot.replace(gate.clone()) {
        prev.resolve(McpGateState::Cancelled);
    }
    gate
}

/// 게이트를 닫는다. (같은 게이트일 때만 슬롯 비움)
pub(crate) fn close_gate(gate: &Arc<McpWaitGate>) {
    let mut slot = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().map(|g| Arc::ptr_eq(g, gate)).unwrap_or(false) {
        *slot = None;
    }
}

fn respond_gate(request_id: &str, call_id: &str, kind: GateKind, next: McpGateState) -> bool {
    let slot = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner());
    match slot.as_ref() {
        Some(g) if g.kind == kind && g.request_id == request_id.trim() && g.call_id == call_id.trim() => {
            g.resolve(next)
        }
        _ => false,
    }
}

/// 승인 카드 응답을 전달한다. (요청·호출 ID 일치 시 true)
pub(crate) fn respond_approval(request_id: &str, call_id: &str, approved: bool) -> bool {
    let next = if approved { McpGateState::Approved } else { McpGateState::Rejected };
    respond_gate(request_id, call_id, GateKind::Approval, next)
}

/// 툴 출력 시크릿 결정("mask" | "raw" | "cancel")을 전달한다.
pub(crate) fn respond_secret(request_id: &str, call_id: &str, decision: &str) -> Result<bool, String> {
    let d = decision.trim().to_ascii_lowercase();
    if !matches!(d.as_str(), "mask" | "raw" | "cancel") {
        return Err("E27:INVALID_SECRET_DECISION".into());
    }
    Ok(respond_gate(request_id, call_id, GateKind::Secret, McpGateState::SecretDecision(d)))
}

/// 스트림 취소·교체 시 해당 요청의 대기 게이트를 즉시 깨운다. (데드락 방지 — `cancel_pet_ai` 연동)
pub(crate) fn cancel_pending_wait(request_id: &str) -> bool {
    let slot = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner());
    match slot.as_ref() {
        Some(g) if g.request_id == request_id.trim() => g.resolve(McpGateState::Cancelled),
        _ => false,
    }
}

// ===================================================================
// 원격 LLM 재전달 전 시크릿 재검사 (프론트 secret-guard 7종 패턴과 동일)
// ===================================================================

fn run_len(bytes: &[u8], start: usize, pred: impl Fn(u8) -> bool) -> usize {
    bytes[start..].iter().take_while(|b| pred(**b)).count()
}

/// PEM 개인키 헤더(`-----BEGIN [A-Z ]*PRIVATE KEY-----`)가 `at`에서 시작하면 헤더 끝 위치를 반환한다.
fn pem_header_end(bytes: &[u8], at: usize, begin: &[u8]) -> Option<usize> {
    if !bytes[at..].starts_with(begin) {
        return None;
    }
    let s = at + begin.len();
    let n = run_len(bytes, s, |b| b.is_ascii_uppercase() || b == b' ');
    let run = &bytes[s..s + n];
    if run.ends_with(b"PRIVATE KEY") && bytes[s + n..].starts_with(b"-----") {
        Some(s + n + 5)
    } else {
        None
    }
}

/// 텍스트에서 시크릿 토큰 구간(바이트 오프셋)을 찾는다. (PEM은 END 또는 텍스트 끝까지 블록 단위)
pub(crate) fn secret_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let token = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &bytes[i..];
        let mut hit: Option<usize> = None;
        if rest.starts_with(b"sk-") {
            let n = run_len(bytes, i + 3, token);
            if n >= 16 {
                hit = Some(i + 3 + n);
            }
        } else if rest.starts_with(b"AIza") {
            let n = run_len(bytes, i + 4, token);
            if n >= 20 {
                hit = Some(i + 4 + n);
            }
        } else if rest.starts_with(b"ghp_") {
            let n = run_len(bytes, i + 4, |b| b.is_ascii_alphanumeric());
            if n >= 20 {
                hit = Some(i + 4 + n);
            }
        } else if rest.starts_with(b"github_pat_") {
            let n = run_len(bytes, i + 11, |b| b.is_ascii_alphanumeric() || b == b'_');
            if n >= 20 {
                hit = Some(i + 11 + n);
            }
        } else if rest.starts_with(b"AKIA") {
            let n = run_len(bytes, i + 4, |b| b.is_ascii_digit() || b.is_ascii_uppercase());
            if n >= 16 {
                hit = Some(i + 4 + 16);
            }
        } else if rest.starts_with(b"Bearer") {
            let ws = run_len(bytes, i + 6, |b| b.is_ascii_whitespace());
            if ws >= 1 {
                let n = run_len(bytes, i + 6 + ws, |b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
                if n >= 20 {
                    hit = Some(i + 6 + ws + n);
                }
            }
        } else if let Some(header_end) = pem_header_end(bytes, i, b"-----BEGIN ") {
            // END 헤더까지(없으면 텍스트 끝까지) 블록 전체를 마스킹 대상으로 잡는다
            let mut end = bytes.len();
            let mut j = header_end;
            while j < bytes.len() {
                if let Some(e) = pem_header_end(bytes, j, b"-----END ") {
                    end = e;
                    break;
                }
                j += 1;
            }
            hit = Some(end);
        }
        match hit {
            Some(end) => {
                spans.push((i, end));
                i = end;
            }
            None => i += 1,
        }
    }
    spans
}

/// 시크릿이 감지되면 축약 샘플(앞 4자 + ••••)을 반환한다.
pub(crate) fn scan_secret(text: &str) -> Option<String> {
    let (s, e) = *secret_spans(text).first()?;
    let token = &text[s..e];
    Some(if token.starts_with("-----BEGIN") {
        "PRIVATE KEY".to_string()
    } else if token.chars().count() <= 6 {
        "••••".to_string()
    } else {
        format!("{}••••", token.chars().take(4).collect::<String>())
    })
}

/// 감지된 시크릿을 `[REDACTED_SECRET]`로 치환한다.
pub(crate) fn mask_secrets(text: &str) -> String {
    let spans = secret_spans(text);
    if spans.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for (s, e) in spans {
        out.push_str(&text[last..s]);
        out.push_str("[REDACTED_SECRET]");
        last = e;
    }
    out.push_str(&text[last..]);
    out
}

// ===================================================================
// 5종 프로바이더 공통 구조화 도구 호출 브리지
// ===================================================================

/// 모델이 요청한 도구 호출 1건
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ToolCallRequest {
    pub server_id: String,
    pub tool: String,
    pub arguments: Value,
}

/// 응답 텍스트에서 `<wobble_tool_call>{...}</wobble_tool_call>` 블록 1개를 파싱한다.
/// 반환: (태그 이전 본문, 호출 요청). 태그가 없거나 JSON이 깨졌으면 None.
pub(crate) fn parse_tool_call_block(text: &str) -> Option<(String, ToolCallRequest)> {
    let start = text.find(TOOL_CALL_OPEN)?;
    let body_start = start + TOOL_CALL_OPEN.len();
    let body_end = text[body_start..]
        .find(TOOL_CALL_CLOSE)
        .map(|i| body_start + i)
        .unwrap_or(text.len());
    let mut inner = text[body_start..body_end].trim();
    // 모델이 코드 펜스로 감싼 경우 제거
    if let Some(rest) = inner.strip_prefix("```") {
        inner = rest.trim_start_matches("json").trim();
        inner = inner.trim_end_matches("```").trim();
    }
    let v: Value = serde_json::from_str(inner).ok()?;
    let server_id = v.get("server_id")?.as_str()?.trim().to_string();
    let tool = v
        .get("tool")
        .or_else(|| v.get("name"))?
        .as_str()?
        .trim()
        .to_string();
    if server_id.is_empty() || tool.is_empty() {
        return None;
    }
    let arguments = v.get("arguments").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
    Some((
        text[..start].to_string(),
        ToolCallRequest {
            server_id,
            tool,
            arguments,
        },
    ))
}

/// 스트리밍 중 화면에 내보내도 안전한 바이트 길이를 계산한다.
/// 태그가 시작되었으면 그 직전까지, 끝부분이 태그 접두사일 수 있으면 그만큼을 보류한다.
pub(crate) fn safe_emit_len(text: &str) -> usize {
    if let Some(pos) = text.find(TOOL_CALL_OPEN) {
        return pos;
    }
    let max_hold = TOOL_CALL_OPEN.len() - 1;
    for hold in (1..=max_hold.min(text.len())).rev() {
        let cut = text.len() - hold;
        if text.is_char_boundary(cut) && TOOL_CALL_OPEN.starts_with(&text[cut..]) {
            return cut;
        }
    }
    text.len()
}

/// 활성 서버별 도구 목록 (프롬프트 주입용)
pub(crate) struct ServerTools {
    pub config: StoredMcpServerConfig,
    pub tools: Vec<McpToolSpec>,
}

/// 도구 목록을 시스템 프롬프트 지시문으로 만든다.
pub(crate) fn build_tool_prompt(servers: &[ServerTools], lang: &str) -> String {
    let mut lines = Vec::new();
    let mut count = 0usize;
    for s in servers {
        for t in &s.tools {
            if count >= 40 {
                break;
            }
            count += 1;
            let schema = if t.input_schema.is_null() {
                "{}".to_string()
            } else {
                truncate_chars(&t.input_schema.to_string(), 600)
            };
            lines.push(format!(
                "- server_id: \"{}\" ({}) / tool: \"{}\" — {} / input schema: {}",
                s.config.id, s.config.name, t.name, t.description, schema
            ));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let head = if lang == "ko" {
        "사용자의 PC에 연결된 로컬 도구(MCP)를 사용할 수 있습니다. 사용 가능한 도구:"
    } else {
        "You can use local tools (MCP) connected to the user's PC. Available tools:"
    };
    let rule = if lang == "ko" {
        format!(
            "도구가 꼭 필요할 때만, 응답 마지막에 정확히 아래 형식의 블록 1개를 출력하고 그 뒤에는 아무것도 쓰지 마세요:\n{TOOL_CALL_OPEN}{{\"server_id\":\"...\",\"tool\":\"...\",\"arguments\":{{...}}}}{TOOL_CALL_CLOSE}\n모든 도구 호출은 사용자가 승인해야 실행됩니다. 도구가 필요 없으면 평소처럼 바로 답하세요."
        )
    } else {
        format!(
            "Only when a tool is truly needed, output exactly one block in this format at the end of your reply and nothing after it:\n{TOOL_CALL_OPEN}{{\"server_id\":\"...\",\"tool\":\"...\",\"arguments\":{{...}}}}{TOOL_CALL_CLOSE}\nEvery tool call runs only after the user approves it. If no tool is needed, answer normally."
        )
    };
    format!("{head}\n{}\n\n{rule}", lines.join("\n"))
}

// ===================================================================
// Tauri 커맨드
// ===================================================================

/// 입력 서버 설정을 기존 DPAPI 시크릿과 병합·정리·검증한다. (빈 이름/명령 E26)
fn resolve_input_server(app: &AppHandle, server: McpServerConfigInput) -> Result<StoredMcpServerConfig, String> {
    let previous = app.state::<SettingsState>().ai_settings().mcp_servers;
    let mut merged = settings::merge_mcp_server_input(&previous, server);
    merged.name = merged.name.trim().to_string();
    merged.command = merged.command.trim().to_string();
    merged.args = merged.args.iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    merged.cwd = merged.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(str::to_string);
    if merged.id.is_empty() {
        merged.id = "mcp_test".into();
    }
    settings::validate_mcp_server(&merged)?;
    Ok(merged)
}

/// 진단 결과의 상세 문구를 현재 UI 언어로 맞춘다.
fn localize_test_result(app: &AppHandle, mut r: McpServerTestResult) -> McpServerTestResult {
    r.detail = crate::error_i18n::localize_error_detail(&crate::error_i18n::current_lang(app), &r.detail);
    r
}

/// `[툴 목록 테스트]`: 임시 프로세스로 initialize → tools/list 진단 (실패도 Ok + diagnosis_kind로 반환)
#[tauri::command]
pub async fn test_mcp_server(app: AppHandle, server: McpServerConfigInput) -> Result<McpServerTestResult, String> {
    let handle = app.clone();
    let result = async move {
        let cfg = resolve_input_server(&handle, server)?;
        let r = tauri::async_runtime::spawn_blocking(move || test_server(&cfg))
            .await
            .map_err(|e| format!("E26:unknown: {e}"))?;
        Ok(localize_test_result(&handle, r))
    }
    .await;
    crate::error_i18n::localize_result(&app, result)
}

/// `[🔄 재시작]`: 풀의 기존 자식 프로세스를 강제 kill 후 재연결
#[tauri::command]
pub async fn restart_mcp_server(app: AppHandle, server_id: String) -> Result<McpServerTestResult, String> {
    let handle = app.clone();
    let result = async move {
        let id = server_id.trim().to_string();
        let cfg = handle
            .state::<SettingsState>()
            .ai_settings()
            .mcp_servers
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "E26:MCP_SERVER_NOT_FOUND: 등록되지 않은 MCP 서버입니다.".to_string())?;
        let r = tauri::async_runtime::spawn_blocking(move || restart_server(&cfg))
            .await
            .map_err(|e| format!("E26:unknown: {e}"))?;
        Ok(localize_test_result(&handle, r))
    }
    .await;
    crate::error_i18n::localize_result(&app, result)
}

/// 승인 카드 응답 (`[✓ 이번만 허용]` / `[✕ 거절]`)
#[tauri::command]
pub fn respond_mcp_tool_approval(request_id: String, call_id: String, approved: bool) -> Result<bool, String> {
    Ok(respond_approval(&request_id, &call_id, approved))
}

/// 툴 출력 시크릿 결정 (`"mask" | "raw" | "cancel"`)
#[tauri::command]
pub fn respond_mcp_tool_secret_decision(request_id: String, call_id: String, decision: String) -> Result<bool, String> {
    respond_secret(&request_id, &call_id, &decision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{McpEnvVarInput, StoredMcpEnvVar};

    #[test]
    fn missing_command_is_diagnosed_as_command_not_found_v37() {
        let cfg = StoredMcpServerConfig {
            id: "t1".into(),
            name: "missing".into(),
            enabled: true,
            command: "npx_missing_cmd_wobble_zz".into(),
            ..Default::default()
        };
        let r = test_server(&cfg);
        assert!(!r.ok);
        assert_eq!(r.diagnosis_kind, "command_not_found");
        assert_eq!(r.hint_key, "mcp_hint_command_not_found");
        assert!(r.tools.is_empty());
    }

    #[test]
    fn non_mcp_process_is_protocol_error_not_hang_v37() {
        // 즉시 종료하는 프로세스 → 연결 끊김 = protocol_error (30초 대기 없이 반환)
        #[cfg(windows)]
        let cfg = StoredMcpServerConfig {
            id: "t2".into(),
            name: "cmd".into(),
            command: "cmd".into(),
            args: vec!["/C".into(), "exit".into(), "0".into()],
            ..Default::default()
        };
        #[cfg(not(windows))]
        let cfg = StoredMcpServerConfig {
            id: "t2".into(),
            name: "true".into(),
            command: "true".into(),
            ..Default::default()
        };
        let started = Instant::now();
        let r = test_server(&cfg);
        assert!(!r.ok);
        assert_eq!(r.diagnosis_kind, "protocol_error");
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn wait_gate_approve_reject_secret_and_cancel_wakes_immediately_v37() {
        let never = AtomicBool::new(false);
        // 승인
        let g = open_gate("r1", "c1", GateKind::Approval);
        let g2 = g.clone();
        let h = std::thread::spawn(move || g2.wait(&AtomicBool::new(false), Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!respond_approval("r1", "wrong", true)); // call_id 불일치 무시
        assert!(!respond_secret("r1", "c1", "mask").unwrap()); // 종류 불일치 무시
        assert!(respond_approval("r1", "c1", true));
        assert_eq!(h.join().unwrap(), McpGateState::Approved);
        assert!(!respond_approval("r1", "c1", false)); // 이미 결정됨
        close_gate(&g);

        // 거절
        let g = open_gate("r2", "c1", GateKind::Approval);
        assert!(respond_approval("r2", "c1", false));
        assert_eq!(g.wait(&never, Duration::from_secs(1)), McpGateState::Rejected);
        close_gate(&g);

        // 시크릿 결정 (잘못된 값은 오류)
        let g = open_gate("r3", "c9", GateKind::Secret);
        assert!(respond_secret("r3", "c9", "bogus").is_err());
        assert!(respond_secret("r3", "c9", "MASK").unwrap());
        assert_eq!(g.wait(&never, Duration::from_secs(1)), McpGateState::SecretDecision("mask".into()));
        close_gate(&g);

        // cancel_pending_wait: 대기 스레드를 즉시 깨운다 (데드락 없음)
        let g = open_gate("r4", "c1", GateKind::Approval);
        let g2 = g.clone();
        let started = Instant::now();
        let h = std::thread::spawn(move || g2.wait(&AtomicBool::new(false), Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!cancel_pending_wait("other"));
        assert!(cancel_pending_wait("r4"));
        assert_eq!(h.join().unwrap(), McpGateState::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(2));
        close_gate(&g);

        // 스트림 취소 플래그만 켜져도 200ms 내 깨어난다
        let g = open_gate("r5", "c1", GateKind::Approval);
        let flag = Arc::new(AtomicBool::new(false));
        let (g2, f2) = (g.clone(), flag.clone());
        let h = std::thread::spawn(move || g2.wait(&f2, Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::SeqCst);
        assert_eq!(h.join().unwrap(), McpGateState::Cancelled);
        close_gate(&g);

        // 새 게이트가 열리면 이전 게이트는 취소로 깨어난다 + 무응답 시간 초과는 거절
        let old = open_gate("r6", "c1", GateKind::Approval);
        let new = open_gate("r7", "c1", GateKind::Secret);
        assert_eq!(old.wait(&never, Duration::from_secs(1)), McpGateState::Cancelled);
        assert_eq!(new.wait(&never, Duration::from_millis(10)), McpGateState::SecretDecision("cancel".into()));
        close_gate(&new);
        let g = open_gate("r8", "c1", GateKind::Approval);
        assert_eq!(g.wait(&never, Duration::from_millis(10)), McpGateState::Rejected);
        close_gate(&g);
    }

    #[test]
    fn secret_scan_matches_seven_patterns_and_masks() {
        let samples = [
            "key sk-test1234567890abcdef123456 end",
            "AIzaSyA1234567890abcdefghijklmn",
            "ghp_abcdefghijklmnopqrstuvwxyz0123",
            "github_pat_11ABCDEFG_abcdefghijklmnop",
            "AKIAIOSFODNN7EXAMPLE",
            "Authorization: Bearer abcdefghijklmnopqrstuvwxyz.123",
            "-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----",
        ];
        for s in samples {
            assert!(scan_secret(s).is_some(), "{s}");
            let masked = mask_secrets(s);
            assert!(masked.contains("[REDACTED_SECRET]"), "{masked}");
            assert!(scan_secret(&masked).is_none(), "{masked}");
        }
        assert_eq!(scan_secret("sk-test1234567890abcdef").unwrap(), "sk-t••••");
        assert_eq!(scan_secret("-----BEGIN PRIVATE KEY-----\nabc").unwrap(), "PRIVATE KEY");
        // PEM은 본문까지 블록 단위로 마스킹 (END 없으면 끝까지)
        assert_eq!(mask_secrets("a\n-----BEGIN PRIVATE KEY-----\nsecretbody"), "a\n[REDACTED_SECRET]");
        // 짧은 토큰·일반 문장은 감지하지 않음 (한글 포함 UTF-8 안전)
        for s in ["sk-short", "AKIA123", "Bearer short", "안녕하세요 일반 문장입니다", ""] {
            assert!(scan_secret(s).is_none(), "{s}");
        }
        assert_eq!(mask_secrets("한글 sk-test1234567890abcdef 끝"), "한글 [REDACTED_SECRET] 끝");
    }

    #[test]
    fn tool_call_bridge_parse_and_safe_emit() {
        let text = "확인해 볼게요.\n<wobble_tool_call>{\"server_id\":\"mcp_1\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"a.md\"}}</wobble_tool_call>";
        let (before, call) = parse_tool_call_block(text).unwrap();
        assert_eq!(before, "확인해 볼게요.\n");
        assert_eq!(call.server_id, "mcp_1");
        assert_eq!(call.tool, "read_file");
        assert_eq!(call.arguments["path"], "a.md");
        // 닫는 태그 누락·코드 펜스도 허용, 인자 누락은 빈 객체
        let (_, c2) = parse_tool_call_block("<wobble_tool_call>```json\n{\"server_id\":\"s\",\"tool\":\"t\"}\n```").unwrap();
        assert_eq!(c2.arguments, json!({}));
        // 태그 없음·깨진 JSON·빈 필드는 None (일반 최종 응답)
        assert!(parse_tool_call_block("일반 답변").is_none());
        assert!(parse_tool_call_block("<wobble_tool_call>{broken</wobble_tool_call>").is_none());
        assert!(parse_tool_call_block("<wobble_tool_call>{\"server_id\":\"\",\"tool\":\"t\"}</wobble_tool_call>").is_none());

        // 스트리밍 안전 출력 길이: 태그 접두사로 끝나면 보류, 태그 시작 이후는 출력하지 않음
        assert_eq!(safe_emit_len("안녕"), "안녕".len());
        assert_eq!(safe_emit_len("답변 <wob"), "답변 ".len());
        assert_eq!(safe_emit_len("답변 <wobble_tool_call>{"), "답변 ".len());
        assert_eq!(safe_emit_len("a < b"), "a < b".len());
    }

    #[test]
    fn tool_output_truncation_and_tools_list_parsing() {
        let long = "가".repeat(MAX_TOOL_OUTPUT_CHARS + 100);
        let out = parse_tool_call_result(&json!({
            "content": [{ "type": "text", "text": long }, { "type": "image", "data": "x" }],
            "isError": true
        }));
        assert_eq!(out.text.chars().count(), MAX_TOOL_OUTPUT_CHARS);
        assert!(out.is_error);
        let tools = parse_tools_list(&json!({
            "tools": [
                { "name": "read_file", "description": "파일 읽기", "inputSchema": { "type": "object" } },
                { "name": "  " },
                { "description": "이름 없음" }
            ]
        }))
        .unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "read_file");
        assert_eq!(parse_tools_list(&json!({})).unwrap_err().kind, "protocol_error");
        // 프롬프트 주입: 도구가 없으면 빈 문자열, 있으면 태그 형식 안내 포함
        assert!(build_tool_prompt(&[], "ko").is_empty());
        let st = ServerTools { config: StoredMcpServerConfig { id: "mcp_1".into(), name: "fs".into(), ..Default::default() }, tools };
        let p = build_tool_prompt(&[st], "en");
        assert!(p.contains("server_id: \"mcp_1\"") && p.contains(TOOL_CALL_OPEN));
    }

    #[test]
    fn mcp_secret_env_merge_mask_and_debug_v26_v37() {
        let prev = vec![StoredMcpServerConfig {
            id: "mcp_1".into(),
            name: "gh".into(),
            command: "node".into(),
            env: vec![StoredMcpEnvVar { key: "GITHUB_TOKEN".into(), is_secret: true, value: "ghp_secretvalue1234567890".into() }],
            ..Default::default()
        }];
        // value_update 미입력 → 기존 시크릿 유지
        let merged = settings::merge_mcp_server_input(
            &prev,
            McpServerConfigInput {
                id: "mcp_1".into(),
                name: "gh".into(),
                command: "node".into(),
                env: vec![McpEnvVarInput { key: "GITHUB_TOKEN".into(), is_secret: true, value_update: Some("  ".into()), clear_value: false }],
                ..Default::default()
            },
        );
        assert_eq!(merged.env[0].value, "ghp_secretvalue1234567890");
        // UI 뷰·Debug에는 평문이 없다
        let view = merged.to_view();
        assert_eq!(view.env[0].value_display, "ghp••••7890");
        assert!(view.env[0].has_value);
        let dbg = format!("{merged:?}");
        assert!(!dbg.contains("ghp_secretvalue1234567890"), "{dbg}");
        // 빈 이름/명령은 E26
        let mut bad = merged.clone();
        bad.command = " ".into();
        assert!(settings::validate_mcp_server(&bad).unwrap_err().starts_with("E26:"));
    }
}
