//! F43: Human-in-the-Loop 로컬 MCP(stdio) 클라이언트
//! - JSON-RPC 2.0 줄바꿈 구분(NDJSON) 프레이밍: `initialize` → `notifications/initialized` → `tools/list` / `tools/call`
//! - Windows `CREATE_NO_WINDOW`, 호출당 30초 타임아웃(초과 시 kill + wait), 출력 8,000자 상한
//! - 4종 구조화 진단(`command_not_found`·`spawn_failed`·`timeout`·`protocol_error`) + `unknown`
//! - `McpWaitGate`(Mutex + Condvar): 모든 `tools/call` 직전 사용자 승인 필수, `cancel_pending_wait`로 즉시 깨워 데드락 방지
//! - 실행 중인 자식 프로세스 풀(`ACTIVE_MCP_SERVERS`)은 `restart_mcp_server`·앱 종료(`shutdown_all`) 시 kill + wait로 회수
//! - v0.7 F50: `McpTransport` 추상화(stdio / Streamable HTTP `2025-06-18`), 원격 진단 `E32`,
//!   `readOnlyHint`/`destructiveHint` 위험도, 병렬 묶음 승인 게이트, 로컬 읽기전용 세션 허용 맵(메모리 전용),
//!   `claude_desktop_config.json` 가져오기 미리보기

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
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
/// v0.7 F50: Streamable HTTP 프로토콜 버전
pub(crate) const MCP_HTTP_PROTOCOL_VERSION: &str = "2025-06-18";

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
    /// v0.7 F50: MCP `annotations.readOnlyHint`
    pub read_only_hint: bool,
    /// v0.7 F50: MCP `annotations.destructiveHint` (미지정 시 읽기전용이 아니면 true로 보수 판정)
    pub destructive_hint: bool,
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
    pub read_only_hint: bool,
    pub destructive_hint: bool,
}

/// 구조화 진단 실패
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct McpFailure {
    pub kind: &'static str,
    pub detail: String,
}

impl McpFailure {
    pub(crate) fn new(kind: &'static str, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// 사용자 노출용 오류 문자열 (`E26:<kind>: 상세`, 원격 인증·연결 실패는 `E32:<kind>: 상세`)
    pub(crate) fn to_error(&self) -> String {
        let code = if matches!(self.kind, "remote_auth_failed" | "remote_connect_failed") { "E32" } else { "E26" };
        format!("{code}:{}: {}", self.kind, self.detail)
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
                    read_only_hint: t.read_only_hint,
                    destructive_hint: t.destructive_hint,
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

/// R3: 자식 프로세스 트리(손자 포함)를 묶는 Windows Job Object
/// - `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: 핸들을 닫거나 앱이 비정상 종료돼도 트리 전체가 종료된다
/// - `npx.cmd → node`처럼 직계 자식이 손자를 띄우는 서버의 고아 프로세스 방지
#[cfg(windows)]
pub(crate) struct ProcessJob(pub(crate) windows_sys::Win32::Foundation::HANDLE);

// HANDLE은 원시 포인터라 자동 Send/Sync가 아니지만, Job 핸들은 스레드 간 공유가 안전한 커널 객체다
#[cfg(windows)]
unsafe impl Send for ProcessJob {}
#[cfg(windows)]
unsafe impl Sync for ProcessJob {}

#[cfg(windows)]
impl ProcessJob {
    /// Job을 만들고 자식 프로세스를 넣는다. (실패 시 None → 호출부는 `child.kill()` 폴백)
    fn attach(child: &Child) -> Option<Self> {
        Self::attach_with_memory_limit(child, None)
    }

    /// v0.7 F47: 프로세스 메모리 상한(`JOB_OBJECT_LIMIT_PROCESS_MEMORY`)을 함께 거는 Job을 만든다.
    /// (`--extract-office` 격리 추출기 — 상한 초과 할당은 자식만 실패/종료되고 메인 앱은 영향 없음)
    pub(crate) fn attach_with_memory_limit(child: &Child, memory_limit: Option<usize>) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        // SAFETY: 이름 없는 Job 생성, 구조체 크기·포인터는 지역 변수 기준으로 유효하며 실패 시 핸들을 닫는다
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if let Some(limit) = memory_limit {
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                info.ProcessMemoryLimit = limit;
            }
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 || AssignProcessToJobObject(job, child.as_raw_handle() as _) == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }

    /// Job 안의 모든 프로세스(손자 포함)를 즉시 종료한다.
    pub(crate) fn terminate(&self) -> bool {
        // SAFETY: 생성 후 Drop 전까지 유효한 Job 핸들
        unsafe { windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1) != 0 }
    }
}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        // SAFETY: 한 번만 닫는다 (KILL_ON_JOB_CLOSE로 남은 프로세스도 함께 종료)
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// 실행 중인 MCP 서버 연결 1건
pub(crate) struct McpConnection {
    /// 자식 프로세스 (kill/try_wait 전용 짧은 잠금 — 호출 중에도 종료 가능)
    child: Mutex<Child>,
    /// R3: 손자 프로세스까지 묶는 Job (부착 실패 시 None → `child.kill()`만 수행)
    #[cfg(windows)]
    job: Option<ProcessJob>,
    io: Mutex<McpIo>,
    stderr_tail: Arc<Mutex<String>>,
    tools: Vec<McpToolSpec>,
    fingerprint: u64,
}

impl McpConnection {
    /// 자식 프로세스 트리를 강제 종료하고 회수한다. (중복 호출 안전)
    /// Windows: Job 일괄 종료(손자 포함) → 직계 `child.kill()` 폴백 → wait
    fn kill(&self) {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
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

/// 설정 지문 (명령·인자·작업 폴더·환경변수·전송 방식·원격 URL·토큰이 바뀌면 풀 연결을 새로 띄운다)
fn fingerprint(cfg: &StoredMcpServerConfig) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    cfg.transport_kind().hash(&mut h);
    cfg.endpoint_url.hash(&mut h);
    cfg.auth_token.hash(&mut h);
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
    // R3: 손자 프로세스가 생기기 전에 최대한 빨리 Job에 넣는다 (실패해도 기동은 계속, 종료 시 child.kill() 폴백)
    #[cfg(windows)]
    let job = ProcessJob::attach(&child);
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
        #[cfg(windows)]
        job,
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
            let ann = t.get("annotations");
            let read_only_hint = ann.and_then(|a| a.get("readOnlyHint")).and_then(Value::as_bool).unwrap_or(false);
            // MCP 스펙 기본값: destructiveHint 미지정 = true (읽기전용이면 의미 없음)
            let destructive_hint = !read_only_hint
                && ann.and_then(|a| a.get("destructiveHint")).and_then(Value::as_bool).unwrap_or(true);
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
                read_only_hint,
                destructive_hint,
            })
        })
        .collect())
}

/// v0.7 F50: MCP 전송 추상화 (stdio 자식 프로세스 / 원격 Streamable HTTP)
pub(crate) trait McpTransport: Send + Sync {
    /// `initialize` → `notifications/initialized` → `tools/list`까지 수행한다.
    fn initialize(&mut self, cancel: Option<&AtomicBool>) -> Result<(), McpFailure>;
    /// 초기화 시 받아 둔 도구 목록
    fn list_tools(&self) -> Vec<McpToolSpec>;
    /// `tools/call` 원본 결과(JSON-RPC result)를 반환한다.
    fn call_tool(&self, name: &str, args: &Value, cancel: Option<&AtomicBool>) -> Result<Value, McpFailure>;
    /// 연결·프로세스 트리를 종료한다. (중복 호출 안전)
    fn shutdown(&self);
    fn is_alive(&self) -> bool;
    fn fingerprint(&self) -> u64;
}

fn initialize_params(protocol_version: &str) -> Value {
    json!({
        "protocolVersion": protocol_version,
        "capabilities": {},
        "clientInfo": { "name": "Wobble", "version": env!("CARGO_PKG_VERSION") },
    })
}

impl McpTransport for McpConnection {
    fn initialize(&mut self, cancel: Option<&AtomicBool>) -> Result<(), McpFailure> {
        let init = self.request("initialize", initialize_params(MCP_PROTOCOL_VERSION), MCP_CALL_TIMEOUT, cancel)?;
        if !init.is_object() {
            return Err(McpFailure::new("protocol_error", "MCP 서버 응답 형식이 올바르지 않습니다."));
        }
        self.notify("notifications/initialized", json!({}))?;
        let list = self.request("tools/list", json!({}), MCP_CALL_TIMEOUT, cancel)?;
        self.tools = parse_tools_list(&list)?;
        Ok(())
    }

    fn list_tools(&self) -> Vec<McpToolSpec> {
        self.tools.clone()
    }

    fn call_tool(&self, name: &str, args: &Value, cancel: Option<&AtomicBool>) -> Result<Value, McpFailure> {
        self.request("tools/call", json!({ "name": name, "arguments": args }), MCP_CALL_TIMEOUT, cancel)
    }

    fn shutdown(&self) {
        self.kill();
    }

    fn is_alive(&self) -> bool {
        McpConnection::is_alive(self)
    }

    fn fingerprint(&self) -> u64 {
        self.fingerprint
    }
}

/// 전송 방식에 맞춰 연결하고 초기화한다.
/// `cancel`이 주어지면 스트림 취소 시 최대 30초×2 대기 없이 즉시 중단한다 (워커가 STREAM_SERIAL을 오래 쥐지 않도록).
fn connect(cfg: &StoredMcpServerConfig, cancel: Option<&AtomicBool>) -> Result<Box<dyn McpTransport>, McpFailure> {
    let mut conn: Box<dyn McpTransport> = if cfg.is_http() {
        Box::new(HttpTransport::new(cfg)?)
    } else {
        Box::new(spawn_process(cfg)?)
    };
    conn.initialize(cancel)?;
    Ok(conn)
}

/// 실행 중인 MCP 서버 풀 (server_id → 연결)
static ACTIVE_MCP_SERVERS: LazyLock<Mutex<HashMap<String, Arc<dyn McpTransport>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 풀에서 살아 있는 연결을 찾고, 없거나 설정이 바뀌었으면 새로 연결한다.
pub(crate) fn ensure_connected(
    cfg: &StoredMcpServerConfig,
    cancel: Option<&AtomicBool>,
) -> Result<Arc<dyn McpTransport>, McpFailure> {
    let fp = fingerprint(cfg);
    if let Some(existing) = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&cfg.id)
        .cloned()
    {
        if existing.fingerprint() == fp && existing.is_alive() {
            return Ok(existing);
        }
    }
    let conn: Arc<dyn McpTransport> = Arc::from(connect(cfg, cancel)?);
    let old = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(cfg.id.clone(), conn.clone());
    if let Some(old) = old {
        old.shutdown();
    }
    Ok(conn)
}

/// 풀에 넣지 않는 임시 연결로 서버를 진단한다. (`[툴 목록 테스트]`)
pub(crate) fn test_server(cfg: &StoredMcpServerConfig) -> McpServerTestResult {
    let started = Instant::now();
    let outcome = connect(cfg, None).map(|conn| {
        let tools = conn.list_tools();
        conn.shutdown();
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
        old.shutdown();
    }
    let outcome = connect(cfg, None).map(|conn| {
        let tools = conn.list_tools();
        ACTIVE_MCP_SERVERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cfg.id.clone(), Arc::from(conn));
        tools
    });
    result_from(outcome, started)
}

/// R4: 풀에서 서버를 빼고 프로세스 트리를 즉시 종료한다. (설정에서 삭제·비활성화 시, 없으면 false)
pub(crate) fn stop_server(server_id: &str) -> bool {
    let removed = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(server_id);
    match removed {
        Some(conn) => {
            conn.shutdown();
            true
        }
        None => false,
    }
}

/// R4: 저장 전후 설정을 비교해 삭제됐거나 비활성화된 서버 ID를 반환한다. (순서 유지·중복 없음)
pub(crate) fn servers_to_stop(previous: &[StoredMcpServerConfig], next: &[StoredMcpServerConfig]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in previous {
        let still_enabled = next.iter().any(|n| n.id == p.id && n.enabled);
        if !still_enabled && !out.contains(&p.id) {
            out.push(p.id.clone());
        }
    }
    out
}

/// 서버의 도구 목록을 반환한다. (필요 시 연결)
pub(crate) fn list_tools(
    cfg: &StoredMcpServerConfig,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<McpToolSpec>, McpFailure> {
    ensure_connected(cfg, cancel).map(|c| c.list_tools())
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
    let result = conn.call_tool(tool, &args, Some(cancel))?;
    Ok(parse_tool_call_result(&result))
}

/// 앱 종료 시 실행 중인 모든 MCP 자식 프로세스 트리(Windows Job 손자 포함)를 종료·회수한다. (고아 프로세스 0건)
pub fn shutdown_all() {
    let drained: Vec<Arc<dyn McpTransport>> = ACTIVE_MCP_SERVERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .map(|(_, c)| c)
        .collect();
    for conn in drained {
        conn.shutdown();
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
    /// v0.7 F50: 병렬 묶음 승인 결과
    BatchDecided(Vec<McpBatchApprovalDecision>),
    Cancelled,
}

/// 게이트 종류 (승인 카드 / 시크릿 확인 바)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GateKind {
    Approval,
    Secret,
    /// v0.7 F50: 병렬 묶음 승인 카드
    Batch,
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
                    GateKind::Approval | GateKind::Batch => McpGateState::Rejected,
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
// v0.7 F50: 원격 Streamable HTTP 전송 (MCP 2025-06-18)
// ===================================================================

/// 원격 MCP 서버 연결 (요청마다 WinHTTP POST, 세션 ID 자동 유지)
pub(crate) struct HttpTransport {
    endpoint: String,
    token: String,
    session_id: Mutex<Option<String>>,
    next_id: AtomicU64,
    tools: Vec<McpToolSpec>,
    fingerprint: u64,
    alive: AtomicBool,
}

/// HTTP 요청 타임아웃 (호출당 30초)
const MCP_HTTP_TIMEOUT_MS: i32 = 30_000;

/// SSE 본문(`text/event-stream`)에서 지정 id의 JSON-RPC 응답을 찾는다. (2025-06-18 / 2024-11-05 공통 `data:` 프레임)
pub(crate) fn parse_sse_jsonrpc(body: &str, id: u64) -> Option<Value> {
    let mut data = String::new();
    let mut found: Option<Value> = None;
    let flush = |data: &mut String, found: &mut Option<Value>| {
        if found.is_none() && !data.trim().is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(data.trim()) {
                *found = pick_jsonrpc_response(v, id);
            }
        }
        data.clear();
    };
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            flush(&mut data, &mut found);
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    flush(&mut data, &mut found);
    found
}

/// 단일 응답 또는 배치 배열에서 id가 일치하는 응답을 고른다.
fn pick_jsonrpc_response(v: Value, id: u64) -> Option<Value> {
    match v {
        Value::Array(items) => items.into_iter().find(|m| m.get("id").and_then(Value::as_u64) == Some(id)),
        m if m.get("id").and_then(Value::as_u64) == Some(id) => Some(m),
        _ => None,
    }
}

/// JSON-RPC 응답에서 result를 꺼낸다. (error면 protocol_error)
fn jsonrpc_result(v: Value) -> Result<Value, McpFailure> {
    if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
        let m = err["message"].as_str().unwrap_or("").to_string();
        return Err(McpFailure::new("protocol_error", format!("MCP 서버가 오류를 반환했습니다: {m}")));
    }
    Ok(v.get("result").cloned().unwrap_or(Value::Null))
}

/// HTTP 상태 코드를 원격 진단으로 분류한다. (401/403 → remote_auth_failed, 그 외 4xx/5xx → remote_connect_failed)
pub(crate) fn classify_remote_status(status: u32) -> Option<&'static str> {
    match status {
        401 | 403 => Some("remote_auth_failed"),
        s if s >= 400 => Some("remote_connect_failed"),
        _ => None,
    }
}

impl HttpTransport {
    fn new(cfg: &StoredMcpServerConfig) -> Result<Self, McpFailure> {
        let endpoint = cfg.endpoint_url.trim().to_string();
        settings::validate_mcp_endpoint_url(&endpoint)
            .map_err(|_| McpFailure::new("remote_connect_failed", "원격 MCP 서버에 연결할 수 없습니다 (E21)"))?;
        Ok(Self {
            endpoint,
            token: cfg.auth_token.trim().to_string(),
            session_id: Mutex::new(None),
            next_id: AtomicU64::new(0),
            tools: Vec::new(),
            fingerprint: fingerprint(cfg),
            alive: AtomicBool::new(true),
        })
    }

    fn headers(&self) -> Vec<String> {
        let mut h = vec![
            "Accept: application/json, text/event-stream".to_string(),
            format!("MCP-Protocol-Version: {MCP_HTTP_PROTOCOL_VERSION}"),
        ];
        if !self.token.is_empty() {
            h.push(format!("Authorization: Bearer {}", self.token));
        }
        if let Some(sid) = self.session_id.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            h.push(format!("Mcp-Session-Id: {sid}"));
        }
        h
    }

    /// 메시지를 POST한다. `id`가 있으면 해당 응답을 파싱해 반환한다.
    fn post(&self, msg: &Value, id: Option<u64>, cancel: Option<&AtomicBool>) -> Result<Value, McpFailure> {
        if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false) {
            return Err(McpFailure::new("unknown", "요청이 취소되었습니다."));
        }
        let headers = self.headers();
        let refs: Vec<&str> = headers.iter().map(String::as_str).collect();
        let body = msg.to_string();
        let resp = crate::ai::http_request_full(
            "POST",
            &self.endpoint,
            &refs,
            Some("application/json"),
            body.as_bytes(),
            MCP_HTTP_TIMEOUT_MS,
            &["Mcp-Session-Id", "Content-Type"],
        )
        .map_err(|e| McpFailure::new("remote_connect_failed", format!("원격 MCP 서버에 연결할 수 없습니다: {e}")))?;
        if let Some(kind) = classify_remote_status(resp.status) {
            if resp.status == 404 {
                // 세션 만료: 다음 요청은 새 세션으로 초기화되도록 연결을 죽은 것으로 표시
                self.alive.store(false, Ordering::SeqCst);
            }
            let detail = if kind == "remote_auth_failed" {
                format!("원격 MCP 서버 인증에 실패했습니다 (HTTP {})", resp.status)
            } else {
                format!("원격 MCP 서버에 연결할 수 없습니다 (HTTP {})", resp.status)
            };
            return Err(McpFailure::new(kind, detail));
        }
        if let Some(Some(sid)) = resp.headers.first() {
            if !sid.is_empty() {
                *self.session_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(sid.clone());
            }
        }
        let Some(id) = id else {
            return Ok(Value::Null);
        };
        let content_type = resp.headers.get(1).cloned().flatten().unwrap_or_default().to_ascii_lowercase();
        let parsed = if content_type.contains("text/event-stream") {
            parse_sse_jsonrpc(&resp.body, id)
        } else {
            serde_json::from_str::<Value>(resp.body.trim())
                .ok()
                .and_then(|v| pick_jsonrpc_response(v, id))
                .or_else(|| parse_sse_jsonrpc(&resp.body, id))
        };
        match parsed {
            Some(v) => jsonrpc_result(v),
            None => Err(McpFailure::new("protocol_error", "원격 MCP 응답 형식이 올바르지 않습니다.")),
        }
    }

    fn request(&self, method: &str, params: Value, cancel: Option<&AtomicBool>) -> Result<Value, McpFailure> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.post(&msg, Some(id), cancel)
    }
}

impl McpTransport for HttpTransport {
    fn initialize(&mut self, cancel: Option<&AtomicBool>) -> Result<(), McpFailure> {
        let init = self.request("initialize", initialize_params(MCP_HTTP_PROTOCOL_VERSION), cancel)?;
        if !init.is_object() {
            return Err(McpFailure::new("protocol_error", "원격 MCP 응답 형식이 올바르지 않습니다."));
        }
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
        self.post(&note, None, cancel)?;
        let list = self.request("tools/list", json!({}), cancel)?;
        self.tools = parse_tools_list(&list)?;
        Ok(())
    }

    fn list_tools(&self) -> Vec<McpToolSpec> {
        self.tools.clone()
    }

    fn call_tool(&self, name: &str, args: &Value, cancel: Option<&AtomicBool>) -> Result<Value, McpFailure> {
        self.request("tools/call", json!({ "name": name, "arguments": args }), cancel)
    }

    fn shutdown(&self) {
        if !self.alive.swap(false, Ordering::SeqCst) {
            return;
        }
        // 세션 종료 통지 (best-effort, 짧은 타임아웃)
        let sid = self.session_id.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(sid) = sid {
            let mut headers = vec![
                format!("Mcp-Session-Id: {sid}"),
                format!("MCP-Protocol-Version: {MCP_HTTP_PROTOCOL_VERSION}"),
            ];
            if !self.token.is_empty() {
                headers.push(format!("Authorization: Bearer {}", self.token));
            }
            let refs: Vec<&str> = headers.iter().map(String::as_str).collect();
            let _ = crate::ai::http_request_full("DELETE", &self.endpoint, &refs, None, &[], 2_000, &[]);
        }
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn fingerprint(&self) -> u64 {
        self.fingerprint
    }
}

/// 원격 MCP 서버가 `local_only` 모드에서 차단 대상인지 검사한다. (loopback 원격 서버는 로컬로 간주 — E30)
pub(crate) fn check_privacy_for_server(cfg: &StoredMcpServerConfig, ai: &settings::AiSettings) -> Result<(), String> {
    let is_remote = cfg.is_http() && !settings::is_loopback_url(&cfg.endpoint_url);
    settings::enforce_privacy_mode(ai, is_remote)
}

// ===================================================================
// v0.7 F50: 위험도 · 병렬 묶음 승인 · 로컬 읽기전용 세션 허용
// ===================================================================

/// 묶음 승인 카드 항목
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct McpBatchApprovalItem {
    pub call_id: String,
    pub server_id: String,
    pub server_name: String,
    /// "stdio" | "http"
    pub transport: String,
    pub tool_name: String,
    pub arguments_json: String,
    /// "readonly" | "destructive" | "remote" | "default"
    pub risk: String,
    pub read_only_hint: bool,
    pub destructive_hint: bool,
    /// true일 때만 UI가 [이 세션 동안 허용] 체크박스를 렌더링
    pub allow_session_eligible: bool,
}

/// 묶음 승인 결정 1건
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpBatchApprovalDecision {
    pub call_id: String,
    pub approved: bool,
    /// 백엔드에서 재검증: 원격/destructive/non-readonly면 무조건 false 강제
    pub allow_for_session: bool,
}

/// 세션 허용 목록 항목
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct McpSessionAllowEntry {
    pub server_id: String,
    pub server_name: String,
    pub tool_name: String,
}

/// 도구 위험도를 판정한다.
pub(crate) fn tool_risk(transport: &str, read_only_hint: bool, destructive_hint: bool) -> &'static str {
    if transport == "http" {
        "remote"
    } else if destructive_hint {
        "destructive"
    } else if read_only_hint {
        "readonly"
    } else {
        "default"
    }
}

/// 세션 허용 대상 엄격 조건: 로컬 stdio + 읽기전용 + 비파괴
pub(crate) fn allow_session_eligible(transport: &str, read_only_hint: bool, destructive_hint: bool) -> bool {
    transport == "stdio" && read_only_hint && !destructive_hint
}

/// 로컬 읽기전용 세션 허용 맵 ((server_id, tool_name) → server_name). 메모리 전용 — 디스크 미저장, 재시작 시 소멸
static SESSION_ALLOWED_TOOLS: LazyLock<Mutex<HashMap<(String, String), String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 세션 허용 여부 (엄격 조건을 다시 만족해야 true — 도구 주석이 바뀌면 자동 무효)
pub(crate) fn is_session_allowed(server_id: &str, tool_name: &str, transport: &str, ro: bool, destructive: bool) -> bool {
    allow_session_eligible(transport, ro, destructive)
        && SESSION_ALLOWED_TOOLS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&(server_id.to_string(), tool_name.to_string()))
}

/// 세션 허용을 등록한다. (조건 미충족 시 등록 거부 → false)
pub(crate) fn register_session_allow(item: &McpBatchApprovalItem) -> bool {
    if !allow_session_eligible(&item.transport, item.read_only_hint, item.destructive_hint) {
        return false;
    }
    SESSION_ALLOWED_TOOLS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((item.server_id.clone(), item.tool_name.clone()), item.server_name.clone());
    true
}

pub(crate) fn session_allow_entries() -> Vec<McpSessionAllowEntry> {
    let map = SESSION_ALLOWED_TOOLS.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<McpSessionAllowEntry> = map
        .iter()
        .map(|((sid, tool), name)| McpSessionAllowEntry {
            server_id: sid.clone(),
            server_name: name.clone(),
            tool_name: tool.clone(),
        })
        .collect();
    out.sort_by(|a, b| (&a.server_name, &a.tool_name).cmp(&(&b.server_name, &b.tool_name)));
    out
}

pub(crate) fn revoke_session_allow(server_id: &str, tool_name: &str) -> bool {
    SESSION_ALLOWED_TOOLS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(server_id.trim().to_string(), tool_name.trim().to_string()))
        .is_some()
}

/// 승인 카드 항목을 만든다.
pub(crate) fn batch_item(
    call_id: &str,
    cfg: &StoredMcpServerConfig,
    spec: Option<&McpToolSpec>,
    tool_name: &str,
    arguments_json: &str,
) -> McpBatchApprovalItem {
    let transport = cfg.transport_kind();
    let ro = spec.map(|t| t.read_only_hint).unwrap_or(false);
    let destructive = spec.map(|t| t.destructive_hint).unwrap_or(true);
    McpBatchApprovalItem {
        call_id: call_id.to_string(),
        server_id: cfg.id.clone(),
        server_name: cfg.name.clone(),
        transport: transport.to_string(),
        tool_name: tool_name.to_string(),
        arguments_json: arguments_json.to_string(),
        risk: tool_risk(transport, ro, destructive).to_string(),
        read_only_hint: ro,
        destructive_hint: destructive,
        allow_session_eligible: allow_session_eligible(transport, ro, destructive),
    }
}

/// 묶음 승인 결정을 대기 중인 게이트에 전달한다. (요청 ID 일치 시 true)
pub(crate) fn respond_batch(request_id: &str, decisions: Vec<McpBatchApprovalDecision>) -> bool {
    let slot = PENDING_MCP_GATE.lock().unwrap_or_else(|e| e.into_inner());
    match slot.as_ref() {
        Some(g) if g.kind == GateKind::Batch && g.request_id == request_id.trim() => {
            g.resolve(McpGateState::BatchDecided(decisions))
        }
        _ => false,
    }
}

/// 묶음 결정 결과를 항목별 (승인 여부) 목록으로 정리하고, 조건을 만족하는 세션 허용만 등록한다.
/// 결정이 누락된 항목은 거절로 처리한다. (무승인 실행 금지)
pub(crate) fn apply_batch_decisions(items: &[McpBatchApprovalItem], decisions: &[McpBatchApprovalDecision]) -> Vec<bool> {
    items
        .iter()
        .map(|item| {
            let Some(d) = decisions.iter().find(|d| d.call_id == item.call_id) else {
                return false;
            };
            if d.approved && d.allow_for_session {
                register_session_allow(item);
            }
            d.approved
        })
        .collect()
}

/// 원격 MCP 인자 E24 검사: 시크릿이 있으면 전송을 보류하고 사용자 결정을 기다린다.
/// 반환: Some(전송할 인자) / None(취소·거절 — 전송하지 않음)
pub(crate) fn guard_remote_args(
    app: &AppHandle,
    request_id: &str,
    call_id: &str,
    cfg: &StoredMcpServerConfig,
    tool_name: &str,
    args: &Value,
    cancelled: &AtomicBool,
) -> Option<Value> {
    if !cfg.is_http() {
        return Some(args.clone());
    }
    let text = args.to_string();
    let Some(sample) = scan_secret(&text) else {
        return Some(args.clone());
    };
    use tauri::Emitter;
    let gate = open_gate(request_id, call_id, GateKind::Secret);
    let _ = app.emit_to(
        "pet-bubble",
        "ai-tool-result",
        json!({
            "request_id": request_id,
            "call_id": call_id,
            "phase": "remote_args",
            "server_name": cfg.name,
            "tool_name": tool_name,
            "status": "pending",
            "output_preview": "",
            "secret_detected": true,
            "secret_sample": sample,
        }),
    );
    let decision = gate.wait(cancelled, MCP_DECISION_TIMEOUT);
    close_gate(&gate);
    match decision {
        McpGateState::SecretDecision(d) if d == "mask" => {
            serde_json::from_str::<Value>(&mask_secrets(&text)).ok().filter(Value::is_object).or(Some(json!({})))
        }
        McpGateState::SecretDecision(d) if d == "raw" => Some(args.clone()),
        _ => None,
    }
}

// ===================================================================
// v0.7 F50: claude_desktop_config.json 가져오기 미리보기
// ===================================================================

/// Claude Desktop 설정 파일 최대 크기 (1MB)
const MAX_CLAUDE_CONFIG_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClaudeImportEnvEntry {
    pub key: String,
    pub value_masked: String,
    pub is_secret_suggested: bool,
    pub raw_value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClaudeImportPreviewServer {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<ClaudeImportEnvEntry>,
    pub already_exists: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClaudeImportPreviewResult {
    pub file_path: String,
    pub servers: Vec<ClaudeImportPreviewServer>,
}

/// env 키가 시크릿으로 보이는지 판정한다. (대소문자 무시 `KEY|TOKEN|SECRET|PASSWORD|PASS|AUTH|CREDENTIAL|BEARER|PAT`)
/// `PAT`은 `PATH` 오탐을 막기 위해 `_` 구분 단어 단위로만 일치시킨다.
pub(crate) fn is_secret_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    const SUBSTR: [&str; 8] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASS", "AUTH", "CREDENTIAL", "BEARER"];
    SUBSTR.iter().any(|p| upper.contains(p)) || upper.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "PAT")
}

/// `claude_desktop_config.json` 본문을 파싱한다. (`mcpServers` 없음·빈 객체 → 빈 목록)
pub(crate) fn parse_claude_desktop_config(
    text: &str,
    existing: &[StoredMcpServerConfig],
) -> Result<Vec<ClaudeImportPreviewServer>, String> {
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|_| "E26:CLAUDE_CONFIG_INVALID: Claude Desktop 설정 파일 형식이 올바르지 않습니다.".to_string())?;
    let Some(servers) = root.get("mcpServers").and_then(Value::as_object) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, v) in servers {
        let Some(command) = v.get("command").and_then(Value::as_str).map(str::trim).filter(|c| !c.is_empty()) else {
            continue;
        };
        let args: Vec<String> = v
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let env: Vec<ClaudeImportEnvEntry> = v
            .get("env")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .map(|(k, val)| {
                        let raw = match val {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        let secret = is_secret_env_key(k);
                        ClaudeImportEnvEntry {
                            key: k.clone(),
                            value_masked: if secret { settings::mask_api_key(&raw) } else { raw.clone() },
                            is_secret_suggested: secret,
                            raw_value: raw,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let already_exists = existing.iter().any(|e| {
            e.name.trim().eq_ignore_ascii_case(name.trim()) || (e.command.trim() == command && e.args == args)
        });
        out.push(ClaudeImportPreviewServer {
            name: name.trim().to_string(),
            command: command.to_string(),
            args,
            env,
            already_exists,
        });
    }
    Ok(out)
}

// ===================================================================
// Tauri 커맨드
// ===================================================================

/// 입력 서버 설정을 기존 DPAPI 시크릿과 병합·정리·검증한다. (빈 이름/명령 E26)
fn resolve_input_server(app: &AppHandle, server: McpServerConfigInput) -> Result<StoredMcpServerConfig, String> {
    let ai = app.state::<SettingsState>().ai_settings();
    let previous = ai.mcp_servers.clone();
    let mut merged = settings::merge_mcp_server_input(&previous, server);
    merged.name = merged.name.trim().to_string();
    merged.command = merged.command.trim().to_string();
    merged.args = merged.args.iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    merged.cwd = merged.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(str::to_string);
    if merged.id.is_empty() {
        merged.id = "mcp_test".into();
    }
    settings::validate_mcp_server(&merged)?;
    // v0.7 F48: local_only 모드에서 외부 원격 MCP 테스트 차단 (E30)
    check_privacy_for_server(&merged, &ai)?;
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
        let ai = handle.state::<SettingsState>().ai_settings();
        let cfg = ai
            .mcp_servers
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| "E26:MCP_SERVER_NOT_FOUND: 등록되지 않은 MCP 서버입니다.".to_string())?;
        check_privacy_for_server(&cfg, &ai)?;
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

/// v0.7 F50: 병렬 묶음 승인 응답 (항목별 승인 + 로컬 readonly 세션 허용 — 백엔드 재검증)
#[tauri::command]
pub fn respond_mcp_batch_approval(request_id: String, decisions: Vec<McpBatchApprovalDecision>) -> Result<bool, String> {
    Ok(respond_batch(&request_id, decisions))
}

/// v0.7 F50: 현재 세션의 로컬 읽기전용 자동 허용 목록 (재시작 시 빈 배열)
#[tauri::command]
pub fn list_mcp_session_allows() -> Vec<McpSessionAllowEntry> {
    session_allow_entries()
}

/// v0.7 F50: 세션 허용 즉시 해제
#[tauri::command]
pub fn revoke_mcp_session_allow(server_id: String, tool_name: String) -> bool {
    revoke_session_allow(&server_id, &tool_name)
}

/// v0.7 F50: `claude_desktop_config.json` 가져오기 미리보기 (시크릿 env 자동 체크 + 마스킹)
#[tauri::command]
pub fn preview_claude_desktop_config(app: AppHandle, file_path: String) -> Result<ClaudeImportPreviewResult, String> {
    let result = (|| {
        const ERR_READ: &str = "E26:CLAUDE_CONFIG_UNREADABLE: Claude Desktop 설정 파일을 읽을 수 없습니다.";
        let path = std::path::Path::new(file_path.trim());
        let meta = std::fs::metadata(path).map_err(|_| ERR_READ.to_string())?;
        if !meta.is_file() || meta.len() > MAX_CLAUDE_CONFIG_BYTES {
            return Err(ERR_READ.to_string());
        }
        let text = std::fs::read_to_string(path).map_err(|_| ERR_READ.to_string())?;
        let existing = app.state::<SettingsState>().ai_settings().mcp_servers;
        Ok(ClaudeImportPreviewResult {
            file_path: file_path.clone(),
            servers: parse_claude_desktop_config(&text, &existing)?,
        })
    })();
    crate::error_i18n::localize_result(&app, result)
}

/// v0.7 F51: `/wf` `mcp_tool` 단계 직접 실행 — 동일 `McpWaitGate` HIL·원격 인자 `E24`·`E30` 필수 경유
#[tauri::command]
pub async fn execute_mcp_tool_direct(
    app: AppHandle,
    request_id: String,
    server_id: String,
    tool_name: String,
    arguments_json: String,
) -> Result<crate::chat_sessions::ToolExecutionRecord, String> {
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        execute_direct_impl(&handle, request_id.trim(), server_id.trim(), tool_name.trim(), &arguments_json)
    })
    .await
    .map_err(|e| format!("E26:unknown: {e}"))
    .and_then(|r| r);
    crate::error_i18n::localize_result(&app, result)
}

fn execute_direct_impl(
    app: &AppHandle,
    request_id: &str,
    server_id: &str,
    tool_name: &str,
    arguments_json: &str,
) -> Result<crate::chat_sessions::ToolExecutionRecord, String> {
    use tauri::Emitter;
    if request_id.is_empty() {
        return Err("E16:INVALID_REQUEST_ID".into());
    }
    let is_pro = app
        .try_state::<crate::license::EntitlementState>()
        .map(|e| e.is_pro())
        .unwrap_or(false);
    if !is_pro {
        return Err("E10:PRO_REQUIRED".into());
    }
    let ai = app.state::<SettingsState>().ai_settings();
    let cfg = ai
        .mcp_servers
        .iter()
        .find(|s| s.id == server_id)
        .cloned()
        .ok_or_else(|| "E26:MCP_SERVER_NOT_FOUND: 등록되지 않은 MCP 서버입니다.".to_string())?;
    if !cfg.enabled {
        return Err("E26:MCP_SERVER_DISABLED: 비활성화된 MCP 서버입니다.".into());
    }
    check_privacy_for_server(&cfg, &ai)?;
    let args: Value = serde_json::from_str(arguments_json.trim())
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| "E26:protocol_error: 도구 인자 JSON이 올바르지 않습니다.".to_string())?;
    let cancelled = AtomicBool::new(false);
    let tools = list_tools(&cfg, Some(&cancelled)).map_err(|f| f.to_error())?;
    let spec = tools.iter().find(|t| t.name == tool_name);
    if spec.is_none() {
        return Err(format!("E26:protocol_error: unknown MCP tool ({tool_name})"));
    }
    let call_id = format!("{request_id}_direct");
    let pretty = serde_json::to_string_pretty(&args).unwrap_or_else(|_| "{}".into());
    let item = batch_item(&call_id, &cfg, spec, tool_name, &pretty);
    let mut record = crate::chat_sessions::ToolExecutionRecord {
        call_id: call_id.clone(),
        server_name: cfg.name.clone(),
        tool_name: tool_name.to_string(),
        arguments_preview: truncate_chars(&args.to_string(), 500),
        status: "error".into(),
        output_preview: None,
        transport: Some(item.transport.clone()),
        risk: Some(item.risk.clone()),
    };
    // Human-in-the-Loop: 세션 허용(로컬 readonly)이 아니면 반드시 승인 카드를 거친다
    if is_session_allowed(&cfg.id, tool_name, &item.transport, item.read_only_hint, item.destructive_hint) {
        record.status = "session_allowed".into();
    } else {
        let gate = open_gate(request_id, &call_id, GateKind::Batch);
        let _ = app.emit_to(
            "pet-bubble",
            "ai-tool-batch-approval-required",
            json!({
                "request_id": request_id,
                "calls": [item.clone()],
                "mode": "bridge",
                "round": 1,
                "max_rounds": 1,
                "from_tool_output": false,
            }),
        );
        let decision = gate.wait(&cancelled, MCP_DECISION_TIMEOUT);
        close_gate(&gate);
        let approved = match decision {
            McpGateState::BatchDecided(d) => apply_batch_decisions(std::slice::from_ref(&item), &d)[0],
            _ => false,
        };
        if !approved {
            record.status = "rejected".into();
            return Ok(record);
        }
        record.status = "approved".into();
    }
    // 원격 서버 인자 E24 검사 (감지 시 사용자 결정 전까지 전송 보류)
    let Some(final_args) = guard_remote_args(app, request_id, &call_id, &cfg, tool_name, &args, &cancelled) else {
        record.status = "rejected".into();
        return Ok(record);
    };
    match call_tool(&cfg, tool_name, &final_args, &cancelled) {
        Ok(out) => {
            if out.is_error {
                record.status = "error".into();
            }
            // 기록 미리보기는 항상 마스킹 (V26)
            record.output_preview = Some(truncate_chars(&mask_secrets(&out.text), MAX_TOOL_OUTPUT_CHARS));
        }
        Err(f) => {
            record.status = "error".into();
            record.output_preview = Some(truncate_chars(&f.to_error(), 2_000));
        }
    }
    Ok(record)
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
    fn servers_to_stop_detects_removed_and_disabled_r4() {
        let srv = |id: &str, enabled: bool| StoredMcpServerConfig {
            id: id.into(),
            name: id.into(),
            enabled,
            command: "npx".into(),
            ..Default::default()
        };
        let prev = vec![srv("a", true), srv("b", true), srv("c", false), srv("d", true)];
        // a 유지, b 삭제, c 계속 비활성, d 비활성화, e 신규
        let next = vec![srv("a", true), srv("c", false), srv("d", false), srv("e", true)];
        assert_eq!(servers_to_stop(&prev, &next), vec!["b".to_string(), "c".into(), "d".into()]);
        assert!(servers_to_stop(&prev, &prev.iter().map(|s| srv(&s.id, true)).collect::<Vec<_>>()).is_empty());
        assert!(servers_to_stop(&[], &next).is_empty());
        // 풀에 없는 서버 종료 요청은 안전하게 false
        assert!(!stop_server("r4_not_running_zz"));
    }

    /// R3: Job Object가 직계 자식뿐 아니라 손자 프로세스까지 종료하는지 (cmd → ping)
    #[cfg(windows)]
    #[test]
    fn job_object_kills_grandchild_processes_r3() {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation, QueryInformationJobObject,
        };
        fn active_processes(job: &ProcessJob) -> u32 {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
            let ok = unsafe {
                QueryInformationJobObject(
                    job.0,
                    JobObjectBasicAccountingInformation,
                    &mut info as *mut _ as *mut core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    std::ptr::null_mut(),
                )
            };
            assert_ne!(ok, 0);
            info.ActiveProcesses
        }
        let cfg = StoredMcpServerConfig {
            id: "r3".into(),
            name: "r3".into(),
            command: "cmd".into(),
            args: vec!["/C".into(), "ping -n 30 127.0.0.1 >nul".into()],
            ..Default::default()
        };
        let conn = spawn_process(&cfg).expect("cmd 실행");
        let job = conn.job.as_ref().expect("Job Object 부착");
        // cmd(자식) + ping(손자)이 Job 안에 잡힐 때까지 대기
        let started = Instant::now();
        while active_processes(job) < 2 && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(active_processes(job) >= 2, "손자 프로세스가 Job에 포함되지 않음");
        conn.kill();
        assert!(!conn.is_alive());
        let started = Instant::now();
        while active_processes(job) > 0 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(active_processes(job), 0, "kill 후 손자 프로세스가 남음");
    }

    /// 전역 게이트 슬롯(PENDING_MCP_GATE)을 쓰는 테스트 직렬화
    static GATE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn wait_gate_approve_reject_secret_and_cancel_wakes_immediately_v37() {
        let _serial = GATE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

    // ---------------- v0.7 F50 ----------------

    #[test]
    fn annotations_risk_and_session_allow_strict_v44() {
        let list = json!({"tools":[
            {"name":"read","annotations":{"readOnlyHint":true}},
            {"name":"write","annotations":{"readOnlyHint":false,"destructiveHint":false}},
            {"name":"rm"}
        ]});
        let tools = parse_tools_list(&list).unwrap();
        assert!(tools[0].read_only_hint && !tools[0].destructive_hint);
        assert!(!tools[1].read_only_hint && !tools[1].destructive_hint);
        // destructiveHint 미지정 = true (보수 판정)
        assert!(tools[2].destructive_hint);
        assert_eq!(tool_risk("stdio", true, false), "readonly");
        assert_eq!(tool_risk("stdio", false, true), "destructive");
        assert_eq!(tool_risk("http", true, false), "remote");
        assert_eq!(tool_risk("stdio", false, false), "default");

        let local = StoredMcpServerConfig { id: "s1".into(), name: "fs".into(), ..Default::default() };
        let remote = StoredMcpServerConfig { id: "r1".into(), name: "web".into(), transport: "http".into(), endpoint_url: "https://mcp.example.com/mcp".into(), ..Default::default() };
        let ro = batch_item("c1", &local, Some(&tools[0]), "read", "{}");
        let rm = batch_item("c2", &local, Some(&tools[2]), "rm", "{}");
        let rem = batch_item("c3", &remote, Some(&tools[0]), "read", "{}");
        assert!(ro.allow_session_eligible && !rm.allow_session_eligible && !rem.allow_session_eligible);
        // 결정 누락 = 거절, allow_for_session은 엄격 조건 재검증 후에만 등록
        let decisions = vec![
            McpBatchApprovalDecision { call_id: "c1".into(), approved: true, allow_for_session: true },
            McpBatchApprovalDecision { call_id: "c3".into(), approved: true, allow_for_session: true },
        ];
        assert_eq!(apply_batch_decisions(&[ro.clone(), rm.clone(), rem.clone()], &decisions), vec![true, false, true]);
        assert!(is_session_allowed("s1", "read", "stdio", true, false));
        assert!(!is_session_allowed("r1", "read", "http", true, false));
        assert!(session_allow_entries().iter().any(|e| e.server_id == "s1" && e.tool_name == "read"));
        assert!(revoke_session_allow("s1", "read"));
        assert!(!is_session_allowed("s1", "read", "stdio", true, false));
    }

    #[test]
    fn batch_gate_wakes_on_decision_and_cancel_v44() {
        let _serial = GATE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let gate = open_gate("req_b", "req_b_b1", GateKind::Batch);
        assert!(!respond_batch("other", vec![]));
        assert!(respond_batch("req_b", vec![McpBatchApprovalDecision { call_id: "x".into(), approved: true, allow_for_session: false }]));
        let never = AtomicBool::new(false);
        assert!(matches!(gate.wait(&never, Duration::from_secs(1)), McpGateState::BatchDecided(d) if d.len() == 1));
        close_gate(&gate);
        // 무응답은 거절로 안전 종료
        let gate = open_gate("req_c", "req_c_b1", GateKind::Batch);
        assert_eq!(gate.wait(&never, Duration::from_millis(10)), McpGateState::Rejected);
        close_gate(&gate);
    }

    #[test]
    fn streamable_http_sse_parsing_and_e32_mapping_v44() {
        let sse = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\n\"result\":{\"tools\":[]}}\n\n";
        // data 프레임 여러 줄 결합 + id 일치 응답 선택
        let sse = sse.replace("\n\"result\"", "\ndata: \"result\"");
        let v = parse_sse_jsonrpc(&sse, 7).unwrap();
        assert!(v["result"]["tools"].is_array());
        assert!(parse_sse_jsonrpc(&sse, 8).is_none());
        assert_eq!(classify_remote_status(401), Some("remote_auth_failed"));
        assert_eq!(classify_remote_status(403), Some("remote_auth_failed"));
        assert_eq!(classify_remote_status(502), Some("remote_connect_failed"));
        assert_eq!(classify_remote_status(200), None);
        assert!(McpFailure::new("remote_auth_failed", "x").to_error().starts_with("E32:remote_auth_failed"));
        assert!(McpFailure::new("timeout", "x").to_error().starts_with("E26:"));
        // 원격 URL 규칙: 외부 http:// 차단(E21 → remote_connect_failed), https 허용
        let bad = StoredMcpServerConfig { transport: "http".into(), endpoint_url: "http://mcp.example.com".into(), ..Default::default() };
        assert!(HttpTransport::new(&bad).is_err());
        let ok = StoredMcpServerConfig { transport: "http".into(), endpoint_url: "https://mcp.example.com/mcp".into(), auth_token: "tok-123".into(), ..Default::default() };
        let t = HttpTransport::new(&ok).unwrap();
        let h = t.headers();
        assert!(h.iter().any(|x| x == "MCP-Protocol-Version: 2025-06-18"));
        assert!(h.iter().any(|x| x == "Accept: application/json, text/event-stream"));
        assert!(h.iter().any(|x| x == "Authorization: Bearer tok-123"));
        *t.session_id.lock().unwrap() = Some("sid-1".into());
        assert!(t.headers().iter().any(|x| x == "Mcp-Session-Id: sid-1"));
    }

    #[test]
    fn local_only_blocks_remote_mcp_e30() {
        let mut ai = settings::AiSettings::default();
        ai.routing.privacy_mode = "local_only".into();
        let remote = StoredMcpServerConfig { transport: "http".into(), endpoint_url: "https://mcp.example.com/mcp".into(), ..Default::default() };
        assert_eq!(check_privacy_for_server(&remote, &ai).unwrap_err(), "E30:LOCAL_ONLY_BLOCKED");
        let loopback = StoredMcpServerConfig { transport: "http".into(), endpoint_url: "http://127.0.0.1:8080/mcp".into(), ..Default::default() };
        assert!(check_privacy_for_server(&loopback, &ai).is_ok());
        assert!(check_privacy_for_server(&StoredMcpServerConfig::default(), &ai).is_ok());
    }

    #[test]
    fn claude_desktop_config_preview_masks_secrets_v44() {
        let text = r#"{"mcpServers":{
            "filesystem":{"command":"npx","args":["-y","@modelcontextprotocol/server-filesystem","C:\\docs"]},
            "github":{"command":"npx","args":["-y","gh"],"env":{"GITHUB_PERSONAL_ACCESS_TOKEN":"ghp_abcdefghijklmnopqrstuvwxyz","PATH":"C:\\bin","GH_PAT":"x123456789"}},
            "remote_only":{"url":"https://x"}
        }}"#;
        let existing = vec![StoredMcpServerConfig { name: "filesystem".into(), command: "npx".into(), ..Default::default() }];
        let servers = parse_claude_desktop_config(text, &existing).unwrap();
        assert_eq!(servers.len(), 2, "command 없는 항목은 건너뜀");
        let fs = servers.iter().find(|s| s.name == "filesystem").unwrap();
        assert!(fs.already_exists);
        let gh = servers.iter().find(|s| s.name == "github").unwrap();
        let tok = gh.env.iter().find(|e| e.key == "GITHUB_PERSONAL_ACCESS_TOKEN").unwrap();
        assert!(tok.is_secret_suggested);
        assert!(!tok.value_masked.contains("abcdefghijklmnop"));
        assert!(!gh.env.iter().find(|e| e.key == "PATH").unwrap().is_secret_suggested, "PATH는 PAT 오탐 금지");
        assert!(gh.env.iter().find(|e| e.key == "GH_PAT").unwrap().is_secret_suggested);
        assert!(parse_claude_desktop_config("{}", &[]).unwrap().is_empty());
        assert!(parse_claude_desktop_config("not json", &[]).unwrap_err().starts_with("E26:"));
    }
}

