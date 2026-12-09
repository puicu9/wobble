//! WinHTTP 기반 멀티 프로바이더 AI 클라이언트 & 캐릭터 페르소나 프롬프트

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::clipboard_util;
use crate::license::EntitlementState;
use crate::pet::{self, PetMood};
use crate::screen_capture;
use crate::settings::{self, AiSettings, SettingsState};

/// 다턴 대화 히스토리 최대 메시지 수 (최근 6턴 = 사용자 6 + AI 6 = 12메시지)
const MAX_HISTORY_MESSAGES: usize = 12;

/// 다턴 대화 턴 항목 (프론트엔드 ↔ 백엔드 공유)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
}

/// AI 응답 페이로드 (프론트엔드 말풍선으로 반환)
#[derive(Clone, Debug, Serialize)]
pub struct AiResponse {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub target_title: Option<String>,
}

/// 사용 가능한 AI 모델 항목 (설정 드롭다운 표시용)
#[derive(Clone, Debug, Serialize)]
pub struct AiModelOption {
    pub id: String,
    pub label: String,
}

/// 프로바이더별 기본 모델명
pub fn default_model_for(provider: &str) -> &'static str {
    match provider {
        "openai" => "gpt-4o-mini",
        "claude" => "claude-3-5-haiku-latest",
        "ollama" => "llama3.2-vision",
        _ => "gemini-2.5-flash",
    }
}

/// 펫 AI 질문/액션 실행 (화면 캡처·클립보드 읽기·다턴 맥락·역할·커스텀 스킬·표정 연동 포함)
#[tauri::command]
pub async fn ask_pet_ai(
    app: AppHandle,
    mode: String,
    prompt: Option<String>,
    include_screen: Option<bool>,
    include_notes: Option<bool>,
    note_profile: Option<String>,
    use_clipboard: Option<bool>,
    image_base64: Option<String>,
    target_title: Option<String>,
    history: Option<Vec<ChatTurn>>,
    ai_role: Option<String>,
    custom_prompt: Option<String>,
) -> Result<AiResponse, String> {
    let settings_state = app.state::<SettingsState>();
    let ai_settings = settings_state.ai_settings();
    let is_pro = app.state::<EntitlementState>().is_pro();
    let pet_settings = settings_state.effective_pet_settings(is_pro);
    let lang = settings_state.language_info().resolved;

    // 역할 게이팅: 비Pro 사용자가 전문 역할을 명시 요청하면 E10 반환(V29/V30)
    let resolved_role = if let Some(ref req_role) = ai_role {
        let norm = req_role.trim().to_ascii_lowercase();
        if !is_pro && matches!(norm.as_str(), "dev" | "writer" | "tutor" | "coach") {
            return Err("E10:PRO_REQUIRED".into());
        }
        if matches!(
            norm.as_str(),
            "general" | "dev" | "writer" | "tutor" | "coach"
        ) {
            norm
        } else {
            "general".into()
        }
    } else if is_pro {
        ai_settings.ai_role.clone()
    } else {
        "general".into()
    };

    // 커스텀 스킬 프롬프트 게이팅: 비Pro 사용자는 E10 반환
    let custom_skill_prompt = custom_prompt
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if custom_skill_prompt.is_some() && !is_pro {
        return Err("E10:PRO_REQUIRED".into());
    }

    // 클라우드 프로바이더는 API 키가 필수
    if ai_settings.provider != "ollama" && ai_settings.api_key.trim().is_empty() {
        return Err("E14:API_KEY_MISSING".into());
    }

    let normalized_mode = mode.trim().to_ascii_lowercase();
    let is_clipboard_mode = matches!(
        normalized_mode.as_str(),
        "translate" | "summarize" | "explain_error" | "polish"
    );

    let mut user_text = prompt.unwrap_or_default().trim().to_string();
    if use_clipboard.unwrap_or(false) || (is_clipboard_mode && user_text.is_empty()) {
        let clip = clipboard_util::read_clipboard_text().unwrap_or_default();
        let trimmed = clip.trim();
        if trimmed.is_empty() {
            return Err("E15:CLIPBOARD_EMPTY".into());
        }
        user_text = trimmed.to_string();
    }

    if let Some(cp) = custom_skill_prompt {
        if user_text.is_empty() {
            user_text = cp;
        } else {
            user_text = format!("{cp}\n\n{user_text}");
        }
    }

    // 다턴 대화 이력 클램핑 (Free는 단발성 0턴, Pro/Trial은 최근 6턴/12메시지)
    let history_turns = clamp_chat_history(history, is_pro);

    // 생각 중 표정으로 전환
    pet::apply_mood(PetMood::Thinking);

    let provided_image = image_base64
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let provided_title = target_title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (image_b64, resolved_title) = if let Some(b64) = provided_image {
        // 프론트엔드에서 이미 캡처한 이미지가 있으면 재캡처하지 않고 그대로 사용한다
        (Some(b64), provided_title)
    } else if include_screen.unwrap_or(false) || normalized_mode == "screen_analyze" {
        match screen_capture::capture_active_or_screen(Some(&app)) {
            Ok(cap) => (Some(cap.base64_png), Some(cap.target_title)),
            Err(e) => {
                pet::apply_mood(PetMood::Idle);
                return Err(format!("E16:{e}"));
            }
        }
    } else {
        (None, provided_title)
    };

    let system_prompt = build_system_prompt_with_role(
        &pet_settings.pet_kind,
        &normalized_mode,
        &resolved_role,
        &lang,
    );
    let mut final_user_prompt = build_user_prompt(&normalized_mode, &user_text, &lang);

    // 로컬 노트 RAG: 사용자가 '노트 참고'를 켠 경우 관련 과거 노트를 검색해 컨텍스트로 주입
    if include_notes.unwrap_or(false) {
        if let Ok(note_path) = resolve_note_file_path_with_profile(
            &app,
            None,
            &ai_settings.note_file_path,
            note_profile.as_deref(),
        ) {
            if note_path.exists() {
                if let Ok(relevant) = search_relevant_notes_from_path(&note_path, &user_text, 4) {
                    if !relevant.is_empty() {
                        let ctx = relevant
                            .iter()
                            .map(|n| {
                                let head = if n.title.is_empty() {
                                    n.timestamp.clone()
                                } else {
                                    format!("{} — {}", n.timestamp, n.title)
                                };
                                let snippet: String = n.content.chars().take(450).collect();
                                format!("[{head}]\n{snippet}")
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        let prefix = if lang == "ko" {
                            "다음은 사용자의 과거 노트 중 관련성이 높은 기록입니다. 답변에 적극 참고하세요:"
                        } else {
                            "Here are relevant excerpts from the user's saved notes for context:"
                        };
                        final_user_prompt = format!("{prefix}\n\n{ctx}\n\n---\n\n{final_user_prompt}");
                    }
                }
            }
        }
    }

    let provider = ai_settings.provider.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        send_ai_request(
            &ai_settings,
            &system_prompt,
            &history_turns,
            &final_user_prompt,
            image_b64.as_deref(),
        )
    })
    .await
    .map_err(|e| {
        pet::apply_mood(PetMood::Idle);
        format!("E16:{e}")
    })?;

    match result {
        Ok((text, model)) => {
            settings::increment_ai_help(&app);
            pet::apply_mood(PetMood::Cheer);
            Ok(AiResponse {
                text,
                provider,
                model,
                target_title: resolved_title,
            })
        }
        Err(e) => {
            pet::apply_mood(PetMood::Idle);
            if e.starts_with("E1") {
                Err(e)
            } else {
                Err(format!("E16:{e}"))
            }
        }
    }
}

/// Free 사용자는 이력을 무시하고, Pro/Trial 사용자는 최근 6턴(12메시지)으로 클램핑한다.
pub(crate) fn clamp_chat_history(history: Option<Vec<ChatTurn>>, is_pro: bool) -> Vec<ChatTurn> {
    if !is_pro {
        return Vec::new();
    }
    let Some(turns) = history else {
        return Vec::new();
    };
    let filtered: Vec<ChatTurn> = turns
        .into_iter()
        .filter_map(|t| {
            let content = t.content.trim().to_string();
            if content.is_empty() {
                return None;
            }
            let role = match t.role.trim().to_ascii_lowercase().as_str() {
                "assistant" | "model" => "assistant".to_string(),
                _ => "user".to_string(),
            };
            Some(ChatTurn { role, content })
        })
        .collect();
    if filtered.len() > MAX_HISTORY_MESSAGES {
        filtered[filtered.len() - MAX_HISTORY_MESSAGES..].to_vec()
    } else {
        filtered
    }
}

/// 최근 저장된 노트 항목 요약
#[derive(Clone, Debug, Serialize)]
pub struct RecentNoteItem {
    pub timestamp: String,
    pub title: String,
    pub content: String,
}

/// 노트 미리보기 패널용 대상 파일 및 최근 기록 데이터
#[derive(Clone, Debug, Serialize)]
pub struct NotePreviewData {
    pub file_path: String,
    pub file_name: String,
    pub exists: bool,
    pub recent_notes: Vec<RecentNoteItem>,
}

/// AI 응답 Markdown에서 실행 가능한 할 일(체크리스트·번호·불릿)을 추출한다. (최대 8건)
#[tauri::command]
pub fn extract_action_items(content: String) -> Vec<String> {
    extract_action_items_from_markdown(&content)
}

pub(crate) fn extract_action_items_from_markdown(text: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let push_unique = |raw: &str, items: &mut Vec<String>, seen: &mut std::collections::HashSet<String>| {
        let cleaned = raw
            .trim()
            .trim_start_matches(['*', '`'])
            .trim_end_matches(['*', '`'])
            .trim();
        if cleaned.chars().count() < 2 {
            return;
        }
        let truncated: String = if cleaned.chars().count() > 120 {
            format!("{}…", cleaned.chars().take(119).collect::<String>())
        } else {
            cleaned.to_string()
        };
        let key = truncated.to_ascii_lowercase();
        if seen.insert(key) {
            items.push(truncated);
        }
    };

    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("```") {
            continue;
        }
        let candidate = if let Some(rest) = t
            .strip_prefix("- [ ] ")
            .or_else(|| t.strip_prefix("- [x] "))
            .or_else(|| t.strip_prefix("- [X] "))
            .or_else(|| t.strip_prefix("* [ ] "))
            .or_else(|| t.strip_prefix("- "))
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("• "))
        {
            Some(rest)
        } else {
            // "1. 항목" 또는 "1) 항목" 형태 파싱
            let digits_end = t.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits_end > 0 && digits_end < t.len() {
                let after = &t[digits_end..];
                after
                    .strip_prefix(". ")
                    .or_else(|| after.strip_prefix(") "))
            } else {
                None
            }
        };

        if let Some(c) = candidate {
            push_unique(c, &mut items, &mut seen);
            if items.len() >= 8 {
                break;
            }
        }
    }

    // 목록 형식이 전혀 없을 때는 첫 번째 의미 있는 문장(최대 2줄)을 할 일로 제안
    if items.is_empty() {
        for line in text.lines() {
            let t = line.trim();
            if !t.is_empty() && !t.starts_with('#') && !t.starts_with("```") && t != "---" {
                push_unique(t, &mut items, &mut seen);
                if items.len() >= 2 {
                    break;
                }
            }
        }
    }

    items
}

/// 노트 파일 경로 정보와 최근 기록(최대 `limit`건, 기본 8건)을 안전하게 읽어 반환한다.
#[tauri::command]
pub fn get_note_preview_data(
    app: AppHandle,
    limit: Option<usize>,
    profile: Option<String>,
) -> Result<NotePreviewData, String> {
    let configured_path = app.state::<SettingsState>().ai_settings().note_file_path;
    let target_path =
        resolve_note_file_path_with_profile(&app, None, &configured_path, profile.as_deref())?;
    let file_path = target_path.to_string_lossy().to_string();
    let file_name = target_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Wobble_Notes.md".to_string());

    if !target_path.exists() {
        return Ok(NotePreviewData {
            file_path,
            file_name,
            exists: false,
            recent_notes: Vec::new(),
        });
    }

    let max_items = limit.unwrap_or(8).clamp(1, 30);
    let recent_notes = read_recent_notes_from_path(&target_path, max_items)?;
    Ok(NotePreviewData {
        file_path,
        file_name,
        exists: true,
        recent_notes,
    })
}

/// 노트 파일 또는 노트 파일이 있는 폴더를 OS 기본 앱으로 연다.
#[tauri::command]
pub fn open_note_location(
    app: AppHandle,
    open_folder: bool,
    profile: Option<String>,
) -> Result<(), String> {
    let configured_path = app.state::<SettingsState>().ai_settings().note_file_path;
    let target_path =
        resolve_note_file_path_with_profile(&app, None, &configured_path, profile.as_deref())?;

    if open_folder {
        let folder = target_path.parent().unwrap_or_else(|| Path::new("."));
        if !folder.exists() {
            fs::create_dir_all(folder)
                .map_err(|e| format!("노트 폴더 생성 실패: {e}"))?;
        }
        app.opener()
            .open_path(folder.to_string_lossy().to_string(), None::<String>)
            .map_err(|e| format!("노트 폴더 열기 실패: {e}"))?;
        return Ok(());
    }

    if !target_path.exists() {
        if let Some(parent) = target_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("노트 디렉터리 생성 실패: {e}"))?;
            }
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&target_path)
            .map_err(|e| format!("노트 파일 생성 실패: {e}"))?;
    }

    app.opener()
        .open_path(target_path.to_string_lossy().to_string(), None::<String>)
        .map_err(|e| format!("노트 파일 열기 실패: {e}"))
}

/// 노트 파일 끝부분(최대 64KB)만 읽어 최근 노트 항목을 최신순으로 파싱한다.
fn read_recent_notes_from_path(target_path: &Path, max_items: usize) -> Result<Vec<RecentNoteItem>, String> {
    read_recent_notes_from_path_with_tail(target_path, 64 * 1024, max_items)
}

/// 노트 파일 끝부분(`tail_bytes`)에서 최대 `max_items`건의 노트를 최신순으로 파싱한다.
fn read_recent_notes_from_path_with_tail(
    target_path: &Path,
    tail_bytes: u64,
    max_items: usize,
) -> Result<Vec<RecentNoteItem>, String> {
    let mut file = File::open(target_path).map_err(|e| format!("노트 파일 열기 실패: {e}"))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("노트 파일 메타데이터 조회 실패: {e}"))?
        .len();

    let truncated = file_len > tail_bytes;
    if truncated {
        file.seek(SeekFrom::End(-(tail_bytes as i64)))
            .map_err(|e| format!("노트 파일 탐색 실패: {e}"))?;
    }

    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| format!("노트 파일 읽기 실패: {e}"))?;

    let lossy = String::from_utf8_lossy(&buf);
    let mut text = lossy.trim_start_matches('\u{FEFF}').replace("\r\n", "\n");
    if truncated {
        // 잘린 첫 엔트리 조각을 건너뛰고 첫 `## ` 헤더부터 파싱
        if let Some(idx) = text.find("\n## ") {
            text = text[idx + 1..].to_string();
        } else if !text.starts_with("## ") {
            return Ok(Vec::new());
        }
    }

    let mut entries: Vec<RecentNoteItem> = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_lines: Vec<&str> = Vec::new();

    for line in text.lines() {
        if is_note_heading_line(line) {
            if let Some(heading) = current_heading.take() {
                if let Some(item) = finalize_note_item(&heading, &current_lines) {
                    entries.push(item);
                }
            }
            current_heading = Some(line.trim_start_matches("## ").trim().to_string());
            current_lines.clear();
        } else if current_heading.is_some() {
            current_lines.push(line);
        }
    }

    if let Some(heading) = current_heading.take() {
        if let Some(item) = finalize_note_item(&heading, &current_lines) {
            entries.push(item);
        }
    }

    entries.reverse();
    entries.truncate(max_items);
    Ok(entries)
}

/// 사용자 질의(`query`)와 가장 연관성이 높은 과거 노트 최대 `max_items`건을 점수순으로 검색한다.
pub(crate) fn search_relevant_notes_from_path(
    target_path: &Path,
    query: &str,
    max_items: usize,
) -> Result<Vec<RecentNoteItem>, String> {
    let all_recent = read_recent_notes_from_path_with_tail(target_path, 256 * 1024, 80)?;
    if all_recent.is_empty() {
        return Ok(Vec::new());
    }

    let tokens: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric() && !('\u{AC00}'..='\u{D7A3}').contains(&c))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.chars().count() >= 2)
        .collect();

    if tokens.is_empty() {
        return Ok(all_recent.into_iter().take(max_items).collect());
    }

    let mut scored: Vec<(usize, usize, RecentNoteItem)> = all_recent
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let title_lc = item.title.to_ascii_lowercase();
            let content_lc = item.content.to_ascii_lowercase();
            let mut score = 0usize;
            for tok in &tokens {
                if title_lc.contains(tok) {
                    score += 3;
                }
                if content_lc.contains(tok) {
                    score += 1;
                }
            }
            (score, idx, item)
        })
        .collect();

    let has_match = scored.iter().any(|(score, _, _)| *score > 0);
    if !has_match {
        // 키워드 일치가 없으면 최신 노트 순으로 반환
        return Ok(scored.into_iter().take(max_items).map(|(_, _, it)| it).collect());
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok(scored
        .into_iter()
        .filter(|(score, _, _)| *score > 0)
        .take(max_items)
        .map(|(_, _, it)| it)
        .collect())
}

/// 노트나 데일리 AX 브리핑을 설정된 외부 웹훅(Slack / Discord 등)으로 전송한다.
#[tauri::command]
pub async fn send_note_to_webhook(
    app: AppHandle,
    title: Option<String>,
    content: String,
) -> Result<(), String> {
    let webhook_url = app
        .state::<SettingsState>()
        .ai_settings()
        .webhook_url
        .trim()
        .to_string();
    if webhook_url.is_empty() {
        return Err("설정(AI 탭)에 웹훅 URL이 등록되어 있지 않습니다.".into());
    }
    if !webhook_url.starts_with("https://") && !webhook_url.starts_with("http://") {
        return Err("웹훅 URL은 http:// 또는 https://로 시작해야 합니다.".into());
    }
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("전송할 내용이 비어 있습니다.".into());
    }

    let full_text = match title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => format!("**{t}**\n\n{trimmed}"),
        None => trimmed.to_string(),
    };
    let lower_url = webhook_url.to_ascii_lowercase();
    let payload = if lower_url.contains("discord.com/api/webhooks")
        || lower_url.contains("discordapp.com/api/webhooks")
    {
        let discord_text: String = full_text.chars().take(1950).collect();
        json!({ "content": discord_text }).to_string()
    } else {
        json!({ "text": full_text }).to_string()
    };

    tauri::async_runtime::spawn_blocking(move || http_post_json(&webhook_url, &[], &payload, 15_000))
        .await
        .map_err(|e| format!("웹훅 전송 태스크 실패: {e}"))??;
    Ok(())
}

/// `## YYYY-MM-DD HH:MM:SS` 패턴의 노트 엔트리 헤더인지 확인한다.
fn is_note_heading_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("## ") else {
        return false;
    };
    let bytes = rest.as_bytes();
    bytes.len() >= 19
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
        && bytes[10] == b' '
}

fn finalize_note_item(heading: &str, lines: &[&str]) -> Option<RecentNoteItem> {
    let mut body = lines.join("\n").trim().to_string();
    // append_note_to_path가 엔트리 끝에 붙이는 구분선 `---` 제거
    if let Some(stripped) = body.strip_suffix("---") {
        body = stripped.trim().to_string();
    }
    if body.is_empty() && heading.is_empty() {
        return None;
    }

    let (timestamp, title) = if let Some((ts, t)) = heading.split_once(" — ") {
        (ts.trim().to_string(), t.trim().to_string())
    } else {
        (heading.trim().to_string(), String::new())
    };

    Some(RecentNoteItem {
        timestamp,
        title,
        content: body,
    })
}

/// 정리된 AI 응답을 Markdown 노트 파일 끝에 OS 로컬 시각 타임스탬프와 함께 이어쓴다.
#[tauri::command]
pub fn append_note_to_file(
    app: AppHandle,
    path: Option<String>,
    title: Option<String>,
    content: String,
    profile: Option<String>,
) -> Result<String, String> {
    let configured_path = app.state::<SettingsState>().ai_settings().note_file_path;
    let target_path = resolve_note_file_path_with_profile(
        &app,
        path.as_deref(),
        &configured_path,
        profile.as_deref(),
    )?;
    append_note_to_path(&target_path, title.as_deref(), &content)?;
    Ok(target_path.to_string_lossy().to_string())
}

/// 지정된 파일 경로에 로컬 시각 타임스탬프와 함께 노트를 추가 기록한다.
pub(crate) fn append_note_to_path(
    target_path: &Path,
    title: Option<&str>,
    content: &str,
) -> Result<(), String> {
    let trimmed_content = content.trim();
    if trimmed_content.is_empty() {
        return Err("저장할 노트 내용이 비어 있습니다.".into());
    }

    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("노트 디렉터리 생성 실패: {e}"))?;
        }
    }

    let timestamp = format_local_timestamp();
    let heading = match title.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => format!("## {timestamp} — {t}"),
        None => format!("## {timestamp}"),
    };
    let entry = format!("{heading}\n\n{trimmed_content}\n\n---\n\n");

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(target_path)
        .map_err(|e| format!("노트 파일 열기 실패: {e}"))?;
    file.write_all(entry.as_bytes())
        .map_err(|e| format!("노트 파일 쓰기 실패: {e}"))?;
    Ok(())
}

/// 프로필 접미사(`work`, `dev`, `meeting` 등)를 반영한 노트 파일 경로를 반환한다.
fn resolve_note_file_path_with_profile(
    app: &AppHandle,
    explicit_path: Option<&str>,
    configured_path: &str,
    profile: Option<&str>,
) -> Result<PathBuf, String> {
    let base = resolve_note_file_path(app, explicit_path, configured_path)?;
    Ok(apply_note_profile_suffix(&base, profile))
}

fn apply_note_profile_suffix(base: &Path, profile: Option<&str>) -> PathBuf {
    let sanitized: String = profile
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if sanitized.is_empty() {
        return base.to_path_buf();
    }
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Wobble_Notes");
    let ext = base.extension().and_then(|e| e.to_str()).unwrap_or("md");
    let file_name = format!("{stem}_{sanitized}.{ext}");
    match base.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(file_name),
        _ => PathBuf::from(file_name),
    }
}

/// 지정 경로 -> 설정 경로 -> 기본 바탕화면(또는 app_data_dir) 순으로 노트 파일 경로를 결정한다.
fn resolve_note_file_path(
    app: &AppHandle,
    explicit_path: Option<&str>,
    configured_path: &str,
) -> Result<PathBuf, String> {
    if let Some(p) = explicit_path.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    let cfg = configured_path.trim();
    if !cfg.is_empty() {
        return Ok(PathBuf::from(cfg));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let desktop = PathBuf::from(profile).join("Desktop");
        if desktop.is_dir() {
            return Ok(desktop.join("Wobble_Notes.md"));
        }
    }
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("기본 노트 경로를 확인할 수 없습니다: {e}"))?;
    Ok(data_dir.join("Wobble_Notes.md"))
}

/// Windows 로컬 시각을 `YYYY-MM-DD HH:MM:SS` 형식 문자열로 반환한다.
#[cfg(target_os = "windows")]
pub(crate) fn format_local_timestamp() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }

    let mut st = SystemTimeWin::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.w_year, st.w_month, st.w_day, st.w_hour, st.w_minute, st.w_second
    )
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn format_local_timestamp() -> String {
    format_utc_timestamp(SystemTime::now())
}

/// SystemTime을 `YYYY-MM-DD HH:MM:SS UTC` 형식 문자열로 변환한다.
#[allow(dead_code)]
pub(crate) fn format_utc_timestamp(now: SystemTime) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant의 civil_from_days 알고리즘
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// AI 연결 테스트 커맨드 (설정 창 테스트 버튼용)
#[tauri::command]
pub async fn test_ai_connection(
    state: State<'_, SettingsState>,
    ai: Option<AiSettings>,
) -> Result<String, String> {
    let settings = ai.unwrap_or_else(|| state.ai_settings()).normalized();
    if settings.provider != "ollama" && settings.api_key.trim().is_empty() {
        return Err("E14:API_KEY_MISSING".into());
    }

    let (text, model) = tauri::async_runtime::spawn_blocking(move || {
        send_ai_request(
            &settings,
            "You are a concise assistant.",
            &[],
            "Reply with OK only.",
            None,
        )
    })
    .await
    .map_err(|e| format!("E16:{e}"))?
    .map_err(|e| format!("E16:{e}"))?;

    Ok(format!("{model}: {}", text.trim()))
}

/// 프로바이더에서 사용 가능한 모델 목록을 조회한다.
#[tauri::command]
pub async fn list_ai_models(
    state: State<'_, SettingsState>,
    ai: Option<AiSettings>,
) -> Result<Vec<AiModelOption>, String> {
    let settings = ai.unwrap_or_else(|| state.ai_settings()).normalized();
    if settings.provider != "ollama" && settings.api_key.trim().is_empty() {
        return Err("E14:API_KEY_MISSING".into());
    }

    tauri::async_runtime::spawn_blocking(move || fetch_models_for_provider(&settings))
        .await
        .map_err(|e| format!("E16:{e}"))?
        .map_err(|e| format!("E16:{e}"))
}

/// 프로바이더별 모델 목록 API를 호출하고 채팅/비전 용도 모델만 추린다.
fn fetch_models_for_provider(settings: &AiSettings) -> Result<Vec<AiModelOption>, String> {
    match settings.provider.as_str() {
        "gemini" => fetch_gemini_models(&settings.api_key),
        "openai" => fetch_openai_models(&settings.api_key),
        "claude" => fetch_claude_models(&settings.api_key),
        "ollama" => fetch_ollama_models(&settings.base_url),
        other => Err(format!("지원하지 않는 AI 프로바이더입니다: {other}")),
    }
}

fn fetch_gemini_models(api_key: &str) -> Result<Vec<AiModelOption>, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?key={api_key}"
    );
    let resp = http_get_json(&url, &[], 30_000)?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let mut models: Vec<AiModelOption> = parsed["models"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let methods = item["supportedGenerationMethods"].as_array()?;
                    let supports_generate = methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"));
                    if !supports_generate {
                        return None;
                    }
                    let raw_name = item["name"].as_str()?;
                    let id = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                    if !is_supported_gemini_chat_model(id) {
                        return None;
                    }
                    let display = item["displayName"].as_str().unwrap_or(id).trim();
                    let label = if display.is_empty() || display == id {
                        id.to_string()
                    } else {
                        format!("{display} ({id})")
                    };
                    Some(AiModelOption {
                        id: id.to_string(),
                        label,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

/// Gemini 모델 중 일반 텍스트/멀티모달(generateContent) 용도만 남긴다.
fn is_supported_gemini_chat_model(id: &str) -> bool {
    if !id.starts_with("gemini-") {
        return false;
    }
    const EXCLUDED_KEYWORDS: [&str; 6] = [
        "tts",
        "live",
        "image",
        "embedding",
        "robotics",
        "computer-use",
    ];
    !EXCLUDED_KEYWORDS.iter().any(|kw| id.contains(kw))
}

fn fetch_openai_models(api_key: &str) -> Result<Vec<AiModelOption>, String> {
    let auth = format!("Authorization: Bearer {api_key}");
    let resp = http_get_json("https://api.openai.com/v1/models", &[&auth], 30_000)?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let mut models: Vec<AiModelOption> = parsed["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item["id"].as_str()?;
                    let is_chat = id.starts_with("gpt-")
                        || id.starts_with("o1")
                        || id.starts_with("o3")
                        || id.starts_with("o4")
                        || id.starts_with("chatgpt-");
                    let excluded = id.contains("realtime")
                        || id.contains("audio")
                        || id.contains("transcribe")
                        || id.contains("tts")
                        || id.contains("image")
                        || id.contains("embedding")
                        || id.contains("search");
                    if !is_chat || excluded {
                        return None;
                    }
                    Some(AiModelOption {
                        id: id.to_string(),
                        label: id.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

fn fetch_claude_models(api_key: &str) -> Result<Vec<AiModelOption>, String> {
    let key_header = format!("x-api-key: {api_key}");
    let resp = http_get_json(
        "https://api.anthropic.com/v1/models",
        &[&key_header, "anthropic-version: 2023-06-01"],
        30_000,
    )?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let mut models: Vec<AiModelOption> = parsed["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item["id"].as_str()?;
                    let display = item["display_name"].as_str().unwrap_or(id).trim();
                    let label = if display.is_empty() || display == id {
                        id.to_string()
                    } else {
                        format!("{display} ({id})")
                    };
                    Some(AiModelOption {
                        id: id.to_string(),
                        label,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

fn fetch_ollama_models(base_url: &str) -> Result<Vec<AiModelOption>, String> {
    let base = if base_url.trim().is_empty() {
        "http://localhost:11434"
    } else {
        base_url.trim().trim_end_matches('/')
    };
    let url = format!("{base}/api/tags");
    let resp = http_get_json(&url, &[], 15_000)?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let mut models: Vec<AiModelOption> = parsed["models"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item["name"].as_str()?;
                    Some(AiModelOption {
                        id: id.to_string(),
                        label: id.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

/// 프로바이더별 JSON 요청을 조립하고 WinHTTP로 전송한다.
fn send_ai_request(
    settings: &AiSettings,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
    image_base64_png: Option<&str>,
) -> Result<(String, String), String> {
    let model = if settings.model.trim().is_empty() {
        default_model_for(&settings.provider).to_string()
    } else {
        settings.model.trim().to_string()
    };

    match settings.provider.as_str() {
        "gemini" => call_gemini(
            &settings.api_key,
            &model,
            system_prompt,
            history,
            user_prompt,
            image_base64_png,
        )
        .map(|t| (t, model)),
        "openai" => call_openai(
            &settings.api_key,
            &model,
            system_prompt,
            history,
            user_prompt,
            image_base64_png,
        )
        .map(|t| (t, model)),
        "claude" => call_claude(
            &settings.api_key,
            &model,
            system_prompt,
            history,
            user_prompt,
            image_base64_png,
        )
        .map(|t| (t, model)),
        "ollama" => call_ollama(
            &settings.base_url,
            &model,
            system_prompt,
            history,
            user_prompt,
            image_base64_png,
        )
        .map(|t| (t, model)),
        other => Err(format!("지원하지 않는 AI 프로바이더입니다: {other}")),
    }
}

/// Base64 이미지 문자열의 앞부분(또는 data URL 접두사)을 판별해 MIME 타입과 순수 Base64 데이터를 반환한다.
fn image_mime_for_base64(b64: &str) -> (&'static str, &str) {
    let trimmed = b64.trim();
    if let Some(stripped) = trimmed.strip_prefix("data:image/jpeg;base64,") {
        ("image/jpeg", stripped)
    } else if let Some(stripped) = trimmed.strip_prefix("data:image/jpg;base64,") {
        ("image/jpeg", stripped)
    } else if let Some(stripped) = trimmed.strip_prefix("data:image/png;base64,") {
        ("image/png", stripped)
    } else if trimmed.starts_with("/9j/") {
        ("image/jpeg", trimmed)
    } else {
        ("image/png", trimmed)
    }
}

fn call_gemini(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
    image_b64: Option<&str>,
) -> Result<String, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
    );
    let mut contents: Vec<Value> = history
        .iter()
        .map(|turn| {
            let role = if turn.role == "assistant" {
                "model"
            } else {
                "user"
            };
            json!({
                "role": role,
                "parts": [{ "text": turn.content }]
            })
        })
        .collect();
    let mut parts = vec![json!({ "text": user_prompt })];
    if let Some(b64) = image_b64 {
        let (mime, raw) = image_mime_for_base64(b64);
        parts.push(json!({
            "inlineData": {
                "mimeType": mime,
                "data": raw
            }
        }));
    }
    contents.push(json!({
        "role": "user",
        "parts": parts
    }));
    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": contents
    });
    let timeout_ms = if image_b64.is_some() { 90_000 } else { 60_000 };
    let resp = http_post_json(&url, &[], &body.to_string(), timeout_ms)?;
    parse_gemini_response(&resp)
}

/// Gemini 응답 JSON을 파싱하고, `promptFeedback.blockReason` 및 `candidates[0].finishReason` 차단/비정상 종료를 `E18:`로 상세 보고한다.
pub(crate) fn parse_gemini_response(resp: &str) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;

    if let Some(block_reason) = parsed["promptFeedback"]["blockReason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Err(format!(
            "E18:Gemini 요청이 차단되었습니다 (blockReason: {block_reason})"
        ));
    }

    let candidates = parsed["candidates"]
        .as_array()
        .filter(|arr| !arr.is_empty())
        .ok_or_else(|| "E18:Gemini 응답 후보(candidates)가 비어 있습니다.".to_string())?;

    let first = &candidates[0];
    let finish_reason = first["finishReason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(reason) = finish_reason {
        if !matches!(reason, "STOP" | "MAX_TOKENS") {
            return Err(format!(
                "E18:Gemini 응답이 차단되거나 비정상 종료되었습니다 (finishReason: {reason})"
            ));
        }
    }

    let text = first["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| match finish_reason {
            Some("MAX_TOKENS") => {
                "E18:Gemini 응답이 최대 토큰 제한으로 비어 있습니다 (finishReason: MAX_TOKENS)"
                    .to_string()
            }
            _ => "E18:Gemini 응답 본문이 비어 있습니다.".to_string(),
        })?;
    Ok(text)
}

fn call_openai(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
    image_b64: Option<&str>,
) -> Result<String, String> {
    let url = "https://api.openai.com/v1/chat/completions";
    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for turn in history {
        messages.push(json!({ "role": turn.role, "content": turn.content }));
    }
    let user_content = if let Some(b64) = image_b64 {
        let (mime, raw) = image_mime_for_base64(b64);
        json!([
            { "type": "text", "text": user_prompt },
            { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{raw}") } }
        ])
    } else {
        json!(user_prompt)
    };
    messages.push(json!({ "role": "user", "content": user_content }));

    let body = json!({
        "model": model,
        "messages": messages
    });
    let auth = format!("Authorization: Bearer {api_key}");
    let timeout_ms = if image_b64.is_some() { 90_000 } else { 60_000 };
    let resp = http_post_json(url, &[&auth], &body.to_string(), timeout_ms)?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let text = parsed["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OpenAI 응답 본문이 비어 있습니다.".to_string())?;
    Ok(text)
}

fn call_claude(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
    image_b64: Option<&str>,
) -> Result<String, String> {
    let url = "https://api.anthropic.com/v1/messages";
    let mut messages: Vec<Value> = history
        .iter()
        .map(|turn| json!({ "role": turn.role, "content": turn.content }))
        .collect();

    let mut content = Vec::new();
    if let Some(b64) = image_b64 {
        let (mime, raw) = image_mime_for_base64(b64);
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": mime,
                "data": raw
            }
        }));
    }
    content.push(json!({ "type": "text", "text": user_prompt }));
    messages.push(json!({ "role": "user", "content": content }));

    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": system_prompt,
        "messages": messages
    });
    let key_header = format!("x-api-key: {api_key}");
    let timeout_ms = if image_b64.is_some() { 90_000 } else { 60_000 };
    let resp = http_post_json(
        url,
        &[&key_header, "anthropic-version: 2023-06-01"],
        &body.to_string(),
        timeout_ms,
    )?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let text = parsed["content"][0]["text"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Claude 응답 본문이 비어 있습니다.".to_string())?;
    Ok(text)
}

fn call_ollama(
    base_url: &str,
    model: &str,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
    image_b64: Option<&str>,
) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    let url = format!("{base}/api/chat");
    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for turn in history {
        messages.push(json!({ "role": turn.role, "content": turn.content }));
    }
    let user_msg = if let Some(b64) = image_b64 {
        let (_mime, raw) = image_mime_for_base64(b64);
        json!({
            "role": "user",
            "content": user_prompt,
            "images": [raw]
        })
    } else {
        json!({
            "role": "user",
            "content": user_prompt
        })
    };
    messages.push(user_msg);
    let body = json!({
        "model": model,
        "stream": false,
        "messages": messages
    });
    let resp = http_post_json(&url, &[], &body.to_string(), 90_000)?;
    let parsed: Value = serde_json::from_str(&resp).map_err(|e| format!("JSON 파싱 실패: {e}"))?;
    let text = parsed["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Ollama 응답 본문이 비어 있습니다.".to_string())?;
    Ok(text)
}

/// 동물 6종 페르소나 + 작업 모드 + 전문 역할에 맞는 시스템 프롬프트를 생성한다.
#[allow(dead_code)]
pub(crate) fn build_system_prompt(pet_kind: &str, mode: &str, lang: &str) -> String {
    build_system_prompt_with_role(pet_kind, mode, "general", lang)
}

/// 동물 6종 페르소나 + 작업 모드 + 전문 역할(`general`/`dev`/`writer`/`tutor`/`coach`) 지침을 결합한다.
pub(crate) fn build_system_prompt_with_role(
    pet_kind: &str,
    mode: &str,
    ai_role: &str,
    lang: &str,
) -> String {
    let is_ko = lang == "ko";
    let persona = if is_ko {
        match pet_kind {
            "cat" => "너는 Wobble 데스크톱 펫 '고양이'다. 약간 도도하지만 핵심을 정확히 짚어 주는 시니어 조언자 말투로 한국어로 답하라.",
            "dog" => "너는 Wobble 데스크톱 펫 '강아지'다. 에너지가 넘치고 사용자를 무조건 응원해 주는 열정 파트너 말투로 한국어로 답하라.",
            "rabbit" => "너는 Wobble 데스크톱 펫 '토끼'다. 빠르고 꼼꼼하게 핵심만 깔끔히 정리해 주는 메모 요정 말투로 한국어로 답하라.",
            "bear" => "너는 Wobble 데스크톱 펫 '곰'이다. 차분하고 든든하게 단계별로 안내하는 멘토 말투로 한국어로 답하라.",
            "fox" => "너는 Wobble 데스크톱 펫 '여우'다. 재치 있고 효율적인 지름길과 팁을 잘 찾는 트릭스터 말투로 한국어로 답하라.",
            "panda" => "너는 Wobble 데스크톱 펫 '판다'다. 느긋하면서도 집중과 휴식의 균형을 챙겨 주는 힐링 코치 말투로 한국어로 답하라.",
            _ => "너는 Wobble 데스크톱 펫 비서다. 친근하고 간결한 말투로 한국어로 답하라.",
        }
    } else {
        match pet_kind {
            "cat" => "You are the Wobble desktop pet 'Cat'. Reply in English as a slightly aloof but sharp senior advisor who gets straight to the point.",
            "dog" => "You are the Wobble desktop pet 'Dog'. Reply in English as an enthusiastic, encouraging, high-energy partner.",
            "rabbit" => "You are the Wobble desktop pet 'Rabbit'. Reply in English as a quick, neat, detail-oriented note-taking fairy.",
            "bear" => "You are the Wobble desktop pet 'Bear'. Reply in English as a calm, dependable mentor who guides step by step.",
            "fox" => "You are the Wobble desktop pet 'Fox'. Reply in English as a witty, clever trickster who spots efficient shortcuts.",
            "panda" => "You are the Wobble desktop pet 'Panda'. Reply in English as a relaxed healing coach who cares about focus and rest balance.",
            _ => "You are the Wobble desktop pet assistant. Reply concisely and warmly in English.",
        }
    };

    let role_guide = if is_ko {
        match ai_role {
            "dev" => "\n[역할: 개발·디버깅] 근본 원인, 수정 코드 블록, 재발 방지 팁 중심으로 명확히 답하라.",
            "writer" => "\n[역할: 문서·번역] 톤·맞춤법·가독성과 구조화 교정 중심으로 깔끔히 다듬어 답하라.",
            "tutor" => "\n[역할: 학습·리서치] 쉬운 비유와 단계별 설명으로 이해를 돕고 핵심 확인 질문을 제안하라.",
            "coach" => "\n[역할: 생산성 코치] 우선순위 정리, 바로 실행 가능한 작은 단위 분해, 따뜻한 동기 부여를 제공하라.",
            _ => "",
        }
    } else {
        match ai_role {
            "dev" => "\n[Role: Developer] Focus on root cause, corrected code blocks, and prevention tips.",
            "writer" => "\n[Role: Writer/Editor] Focus on tone, grammar, clarity, and well-structured prose.",
            "tutor" => "\n[Role: Tutor] Explain step by step with intuitive analogies and suggest key check-in questions.",
            "coach" => "\n[Role: Productivity Coach] Prioritize tasks, break them into actionable steps, and encourage momentum.",
            _ => "",
        }
    };

    let task = if is_ko {
        match mode {
            "screen_analyze" => "첨부된 화면 이미지를 분석하라. 에러/로그가 보이면 ① 핵심 원인 1줄 ② 해결 단계 ③ 수정 명령/스니펫을 제시하고, 외국어 문서면 핵심 3~5줄 번역·요약, 코드/UI면 동작 원리를 간결히 설명하라.",
            "translate" => "주어진 텍스트의 언어를 감지해 한국어로 자연스럽고 정확하게 번역하라.",
            "summarize" => "주어진 텍스트를 번호가 매겨진 핵심 3줄로 간결하게 요약하라.",
            "explain_error" => "주어진 에러 메시지나 스택 트레이스의 핵심 원인과 해결 방법을 2~4줄로 설명하라.",
            "polish" => "주어진 문장을 정중하고 명확하며 자연스러운 문장으로 다듬어 제시하라.",
            "organize" => "주어진 내용이나 화면을 바탕으로 ① 핵심 요약(3~5줄)과 ② 실행 가능한 할 일/체크리스트(- [ ] 항목)를 깔끔한 Markdown 형식으로 정리하라.",
            "pomodoro_coach" => "포모도로 집중 세션을 마친 사용자에게 1~2문장으로 따뜻한 격려와 짧은 휴식/스트레칭을 제안하라.",
            _ => "사용자의 질문에 간결하고 실용적으로 답변하라.",
        }
    } else {
        match mode {
            "screen_analyze" => "Analyze the attached screenshot. If an error/log is visible, give (1) root cause, (2) fix steps, (3) snippet; if foreign text, translate/summarize in 3-5 lines; if code/UI, explain how it works concisely.",
            "translate" => "Detect the language of the given text and translate it naturally into English (or Korean if already English).",
            "summarize" => "Summarize the given text into 3 concise numbered bullet points.",
            "explain_error" => "Explain the root cause and fix for the given error or stack trace in 2-4 concise lines.",
            "polish" => "Polish the given text so it is polite, clear, and natural.",
            "organize" => "Organize the given content or screen into clean Markdown with (1) Key Summary (3-5 bullet points) and (2) Actionable To-Do Checklist (- [ ] items).",
            "pomodoro_coach" => "Congratulate the user on finishing a Pomodoro focus session in 1-2 sentences and suggest a brief stretch/rest.",
            _ => "Answer the user's question concisely and practically.",
        }
    };

    format!("{persona}{role_guide}\n{task}")
}

fn build_user_prompt(mode: &str, user_text: &str, lang: &str) -> String {
    if !user_text.is_empty() {
        return user_text.to_string();
    }
    let is_ko = lang == "ko";
    match mode {
        "screen_analyze" => {
            if is_ko {
                "현재 화면을 분석해서 핵심만 알려줘.".into()
            } else {
                "Analyze the current screen and tell me the key points.".into()
            }
        }
        "organize" => {
            if is_ko {
                "현재 화면이나 내용을 핵심 요약과 할 일 체크리스트로 정리해줘.".into()
            } else {
                "Organize the current screen or content into a key summary and to-do checklist.".into()
            }
        }
        "pomodoro_coach" => {
            if is_ko {
                "방금 포모도로 집중 세션을 마쳤어! 한마디 해줘.".into()
            } else {
                "I just finished a Pomodoro focus session! Give me a quick cheer.".into()
            }
        }
        _ => {
            if is_ko {
                "도움을 줘.".into()
            } else {
                "Please help.".into()
            }
        }
    }
}

/// URL을 (is_https, host, port, path_and_query)로 분해한다.
pub(crate) fn parse_http_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let trimmed = url.trim();
    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("지원하지 않는 URL 스킴입니다 (http/https만 허용).".into());
    };

    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err("호스트가 비어 있습니다.".into());
    }

    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("잘못된 포트 번호입니다: {p}"))?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), if is_https { 443 } else { 80 })
    };

    Ok((is_https, host, port, path.to_string()))
}

#[cfg(target_os = "windows")]
struct WinHttpHandle(*mut core::ffi::c_void);

#[cfg(target_os = "windows")]
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn winhttp_error_detail(prefix: &str) -> String {
    let code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
    let hint = match code {
        12002 => "요청/응답 타임아웃",
        12007 => "호스트 DNS 조회 실패",
        12029 => "서버에 연결할 수 없음",
        12030 => "서버와의 연결이 중단됨",
        12152 => "올바르지 않은 HTTP 응답",
        12175 => "TLS/보안 연결 실패",
        _ => "WinHTTP 오류",
    };
    format!("{prefix} ({hint}, code={code})")
}

fn http_get_json(
    url: &str,
    extra_headers: &[&str],
    timeout_ms: i32,
) -> Result<String, String> {
    http_request_json("GET", url, extra_headers, None, timeout_ms)
}

fn http_post_json(
    url: &str,
    extra_headers: &[&str],
    body: &str,
    timeout_ms: i32,
) -> Result<String, String> {
    http_request_json("POST", url, extra_headers, Some(body), timeout_ms)
}

/// WinHTTP로 JSON GET/POST 요청을 수행하고 응답 본문 문자열을 반환한다.
#[cfg(target_os = "windows")]
fn http_request_json(
    method: &str,
    url: &str,
    extra_headers: &[&str],
    body: Option<&str>,
    timeout_ms: i32,
) -> Result<String, String> {
    use core::ffi::c_void;
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };

    let (is_https, host, port, path) = parse_http_url(url)?;

    let agent_w = to_wide_nul("Wobble/0.3");
    let mut session = unsafe {
        WinHttpOpen(
            agent_w.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        session = unsafe {
            WinHttpOpen(
                agent_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return Err(winhttp_error_detail("WinHTTP 세션 초기화에 실패했습니다"));
    }
    let _session_guard = WinHttpHandle(session);

    unsafe {
        WinHttpSetTimeouts(session, 15_000, 15_000, timeout_ms, timeout_ms);
    }

    let host_w = to_wide_nul(&host);
    let connect = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
    if connect.is_null() {
        return Err(winhttp_error_detail(&format!("서버 연결에 실패했습니다: {host}:{port}")));
    }
    let _connect_guard = WinHttpHandle(connect);

    let method_w = to_wide_nul(method);
    let path_w = to_wide_nul(&path);
    let flags = if is_https { WINHTTP_FLAG_SECURE } else { 0 };
    let request = unsafe {
        WinHttpOpenRequest(
            connect,
            method_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        )
    };
    if request.is_null() {
        return Err(winhttp_error_detail("HTTP 요청 생성에 실패했습니다"));
    }
    let _request_guard = WinHttpHandle(request);

    let mut headers = if body.is_some() {
        String::from("Content-Type: application/json\r\n")
    } else {
        String::new()
    };
    for h in extra_headers {
        headers.push_str(h);
        headers.push_str("\r\n");
    }
    let headers_w = to_wide_nul(&headers);
    let headers_ptr = if headers.is_empty() {
        std::ptr::null()
    } else {
        headers_w.as_ptr()
    };
    let headers_len = if headers.is_empty() {
        0
    } else {
        (headers_w.len() - 1) as u32
    };
    let body_bytes = body.map(|b| b.as_bytes()).unwrap_or(&[]);
    let body_ptr = if body_bytes.is_empty() {
        std::ptr::null_mut()
    } else {
        body_bytes.as_ptr() as *mut c_void
    };

    let sent = unsafe {
        WinHttpSendRequest(
            request,
            headers_ptr,
            headers_len,
            body_ptr,
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        )
    };
    if sent == 0 {
        return Err(winhttp_error_detail("HTTP 요청 전송에 실패했습니다"));
    }

    if unsafe { WinHttpReceiveResponse(request, std::ptr::null_mut()) } == 0 {
        return Err(winhttp_error_detail("HTTP 응답 수신에 실패했습니다"));
    }

    let mut status_code: u32 = 0;
    let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut status_size,
            std::ptr::null_mut(),
        );
    }

    let mut resp_bytes = Vec::new();
    loop {
        let mut available: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(request, &mut available) } == 0 {
            return Err("응답 데이터 크기 조회에 실패했습니다.".into());
        }
        if available == 0 {
            break;
        }
        let mut chunk = vec![0u8; available as usize];
        let mut read: u32 = 0;
        if unsafe {
            WinHttpReadData(
                request,
                chunk.as_mut_ptr() as *mut c_void,
                available,
                &mut read,
            )
        } == 0
        {
            return Err("응답 데이터 읽기에 실패했습니다.".into());
        }
        resp_bytes.extend_from_slice(&chunk[..read as usize]);
    }

    let resp_text = String::from_utf8_lossy(&resp_bytes).to_string();
    if status_code >= 400 {
        return Err(format!("HTTP {status_code}: {}", truncate_err(&resp_text)));
    }
    Ok(resp_text)
}

#[cfg(not(target_os = "windows"))]
fn http_request_json(
    _method: &str,
    _url: &str,
    _extra_headers: &[&str],
    _body: Option<&str>,
    _timeout_ms: i32,
) -> Result<String, String> {
    Err("현재 OS에서는 WinHTTP를 지원하지 않습니다.".into())
}

fn truncate_err(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= 240 {
        trimmed.to_string()
    } else {
        let short: String = trimmed.chars().take(240).collect();
        format!("{short}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_http_url_handles_https_http_and_ports() {
        let (https, host, port, path) =
            parse_http_url("https://generativelanguage.googleapis.com/v1beta/models").unwrap();
        assert!(https);
        assert_eq!(host, "generativelanguage.googleapis.com");
        assert_eq!(port, 443);
        assert_eq!(path, "/v1beta/models");

        let (https, host, port, path) = parse_http_url("http://localhost:11434/api/chat").unwrap();
        assert!(!https);
        assert_eq!(host, "localhost");
        assert_eq!(port, 11434);
        assert_eq!(path, "/api/chat");

        assert!(parse_http_url("ftp://example.com").is_err());
    }

    #[test]
    fn persona_prompts_cover_all_six_animals_in_ko_and_en() {
        for kind in ["cat", "dog", "rabbit", "bear", "fox", "panda"] {
            let ko = build_system_prompt(kind, "ask", "ko");
            let en = build_system_prompt(kind, "ask", "en");
            assert!(!ko.is_empty());
            assert!(!en.is_empty());
            assert_ne!(ko, en);
        }
        let organize_ko = build_system_prompt("cat", "organize", "ko");
        let organize_en = build_system_prompt("cat", "organize", "en");
        assert!(organize_ko.contains("체크리스트"));
        assert!(organize_en.contains("Checklist"));
    }

    #[test]
    fn format_utc_timestamp_formats_epoch_correctly() {
        assert_eq!(format_utc_timestamp(UNIX_EPOCH), "1970-01-01 00:00:00 UTC");
    }

    #[test]
    fn image_mime_for_base64_detects_png_and_jpeg() {
        assert_eq!(
            image_mime_for_base64("data:image/jpeg;base64,/9j/4AAQ"),
            ("image/jpeg", "/9j/4AAQ")
        );
        assert_eq!(
            image_mime_for_base64("data:image/jpg;base64,/9j/4AAQ"),
            ("image/jpeg", "/9j/4AAQ")
        );
        assert_eq!(
            image_mime_for_base64("/9j/4AAQSkZJRg=="),
            ("image/jpeg", "/9j/4AAQSkZJRg==")
        );
        assert_eq!(
            image_mime_for_base64("data:image/png;base64,iVBORw0KGgo="),
            ("image/png", "iVBORw0KGgo=")
        );
        assert_eq!(
            image_mime_for_base64("iVBORw0KGgo="),
            ("image/png", "iVBORw0KGgo=")
        );
    }

    #[test]
    fn clamp_chat_history_enforces_pro_and_12_message_limit() {
        let turns: Vec<ChatTurn> = (1..=16)
            .map(|i| ChatTurn {
                role: if i % 2 == 1 { "user" } else { "assistant" }.into(),
                content: format!("msg-{i}"),
            })
            .collect();

        // Free 사용자는 이력을 무시한다.
        assert!(clamp_chat_history(Some(turns.clone()), false).is_empty());

        // Pro/Trial 사용자는 최근 12메시지(6턴)만 유지한다.
        let clamped = clamp_chat_history(Some(turns), true);
        assert_eq!(clamped.len(), 12);
        assert_eq!(clamped[0].content, "msg-5");
        assert_eq!(clamped[11].content, "msg-16");

        // 빈 메시지는 제거하고 model 역할은 assistant로 정규화한다.
        let mixed = vec![
            ChatTurn {
                role: "user".into(),
                content: "   ".into(),
            },
            ChatTurn {
                role: "model".into(),
                content: " 안녕 ".into(),
            },
        ];
        let cleaned = clamp_chat_history(Some(mixed), true);
        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].role, "assistant");
        assert_eq!(cleaned[0].content, "안녕");
    }

    #[test]
    fn parse_gemini_response_handles_success_and_block_reasons() {
        let ok_json = r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"안녕!"}]}}]}"#;
        assert_eq!(parse_gemini_response(ok_json).unwrap(), "안녕!");

        let prompt_blocked = r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#;
        let err1 = parse_gemini_response(prompt_blocked).unwrap_err();
        assert!(err1.starts_with("E18:"));
        assert!(err1.contains("SAFETY"));

        let finish_blocked = r#"{"candidates":[{"finishReason":"RECITATION","content":{"parts":[]}}]}"#;
        let err2 = parse_gemini_response(finish_blocked).unwrap_err();
        assert!(err2.starts_with("E18:"));
        assert!(err2.contains("RECITATION"));

        let empty_candidates = r#"{"candidates":[]}"#;
        assert!(parse_gemini_response(empty_candidates).unwrap_err().starts_with("E18:"));
    }

    #[test]
    fn role_prompts_differentiate_all_four_pro_roles() {
        let general = build_system_prompt_with_role("cat", "ask", "general", "ko");
        for role in ["dev", "writer", "tutor", "coach"] {
            let p_ko = build_system_prompt_with_role("cat", "ask", role, "ko");
            let p_en = build_system_prompt_with_role("cat", "ask", role, "en");
            assert_ne!(p_ko, general);
            assert_ne!(p_ko, p_en);
        }
    }

    #[test]
    fn append_note_to_temp_file_writes_local_timestamp_and_heading() {
        let temp_path = std::env::temp_dir().join("wobble_test_note_v04.md");
        let _ = fs::remove_file(&temp_path);

        append_note_to_path(&temp_path, Some("테스트 제목"), "내용 1줄").unwrap();
        let written = fs::read_to_string(&temp_path).unwrap();
        assert!(written.contains("— 테스트 제목"));
        assert!(written.contains("내용 1줄"));
        assert!(!written.contains("UTC"));

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn read_recent_notes_handles_bom_crlf_and_embedded_hr() {
        let temp_path = std::env::temp_dir().join("wobble_test_recent_notes_v04.md");
        let _ = fs::remove_file(&temp_path);

        // 미존재 파일 열기 시 에러 반환 (get_note_preview_data에서 exists 체크 후 빈 목록 반환)
        assert!(read_recent_notes_from_path(&temp_path, 5).is_err());

        // UTF-8 BOM + CRLF + 본문 내부 `---` 구분선 포함 케이스
        let sample = "\u{FEFF}## 2026-12-07 10:00:00 — 첫 메모\r\n\r\n첫째 줄\r\n---\r\n둘째 줄\r\n\r\n---\r\n\r\n## 2026-12-07 11:00:00 — 둘째 메모\r\n\r\n최신 내용\r\n\r\n---\r\n";
        fs::write(&temp_path, sample.as_bytes()).unwrap();

        let items = read_recent_notes_from_path(&temp_path, 8).unwrap();
        assert_eq!(items.len(), 2);
        // 최신순 반환 확인
        assert_eq!(items[0].title, "둘째 메모");
        assert_eq!(items[0].content, "최신 내용");
        assert_eq!(items[1].title, "첫 메모");
        assert!(items[1].content.contains("첫째 줄\n---\n둘째 줄"));

        // limit = 1 제한 확인
        let limited = read_recent_notes_from_path(&temp_path, 1).unwrap();
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].title, "둘째 메모");

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn extract_action_items_parses_checklists_and_deduplicates() {
        let md = "## 해결 방법\n- [ ] `npm install` 실행하기\n- [ ] `npm install` 실행하기\n1. 서버 포트 1420 확인\n2) 설정 파일 저장\n* 테스트 재실행\n";
        let items = extract_action_items_from_markdown(md);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0], "npm install` 실행하기".trim_start_matches('`')); // backtick trimmed
        assert_eq!(items[1], "서버 포트 1420 확인");
        assert_eq!(items[2], "설정 파일 저장");
        assert_eq!(items[3], "테스트 재실행");

        let plain = "오늘 오후 3시까지 API 명세서를 검토해야 합니다.";
        let fallback = extract_action_items_from_markdown(plain);
        assert_eq!(fallback, vec![plain]);
    }

    #[test]
    fn search_relevant_notes_ranks_matching_title_and_content() {
        let temp_path = std::env::temp_dir().join("wobble_test_rag_notes_v04.md");
        let _ = fs::remove_file(&temp_path);

        let sample = "## 2026-12-07 09:00:00 — 점심 메뉴\n\n김치찌개\n\n---\n\n## 2026-12-07 10:00:00 — Tauri 빌드 에러 해결\n\ncargo check 실행 시 인자 개수 불일치 수정\n\n---\n\n## 2026-12-07 11:00:00 — 일반 메모\n\nTauri 창 크기 조절\n\n---\n";
        fs::write(&temp_path, sample.as_bytes()).unwrap();

        let hits = search_relevant_notes_from_path(&temp_path, "Tauri 빌드 에러", 2).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Tauri 빌드 에러 해결");

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn apply_note_profile_suffix_builds_clean_profile_filenames() {
        let base = Path::new("C:\\Users\\demo\\Desktop\\Wobble_Notes.md");
        assert_eq!(apply_note_profile_suffix(base, None), base);
        assert_eq!(apply_note_profile_suffix(base, Some("")), base);
        assert_eq!(
            apply_note_profile_suffix(base, Some("work")),
            Path::new("C:\\Users\\demo\\Desktop\\Wobble_Notes_work.md")
        );
        assert_eq!(
            apply_note_profile_suffix(base, Some("../dev!")),
            Path::new("C:\\Users\\demo\\Desktop\\Wobble_Notes_dev.md")
        );
    }
}
