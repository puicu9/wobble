/** 한/영 다국어 사전 및 DOM 번역 도우미 (`auto` OS 로케일 해석 결과 기준) */
export type ResolvedLang = "ko" | "en";

let currentlang: ResolvedLang = "ko";

const KO = {
  // 창 제목 & 탭
  window_title: "Wobble 설정",
  tab_cursor: "커서",
  tab_pet: "펫",
  tab_ai: "AI 펫",
  tab_pro: "Pro / 정보",
  tabs_aria: "설정 분류",
  pro_badge: "PRO",

  // 플랜 상태 알약
  plan_pill_free: "Free",
  plan_pill_trial: "Trial D-{days}",
  plan_pill_expired: "체험 만료",
  plan_pill_pro: "Pro",

  // 저장 표시 & 공통 버튼
  save_idle: "변경 사항은 바로 저장됩니다",
  save_saving: "저장 중…",
  save_saved: "저장됨",
  save_error: "설정을 저장하지 못했습니다. 잠시 뒤 다시 바꿔 보세요.",
  btn_close: "닫기",
  btn_ok: "확인",
  btn_cancel: "취소",
  btn_apply: "적용",
  btn_pick_image: "이미지 선택…",
  btn_pick_cutout: "사진 누끼 따기…",

  // 첫 실행 배너 (C9)
  firstrun_title: "Wobble이 실행되었습니다",
  firstrun_desc:
    "이 창을 닫아도 작업표시줄 오른쪽 알림 영역(트레이)에서 계속 동작합니다. 마우스를 좌우로 빠르게 흔들어 보세요.",

  // S2 커서 탭
  cursor_empty_title: "아직 고른 이미지가 없습니다",
  cursor_empty_desc:
    "오른쪽에서 이미지를 고르거나 창에 끌어다 놓으세요. 그 전까지 흔들면 기본 링으로 표시합니다.",
  cursor_hint: "마우스를 좌우로 빠르게 흔들어 실제 모습을 확인하세요.",
  hotspot_title: "실제 커서 끝",
  tag_preview_ring: "미리보기 전용 · 실제론 기본 링",
  tag_preview_emoji: "미리보기 전용 · 실제론 단일 이모지",
  tag_fallback_ring: "기본 링으로 대체 중",
  missing_cursor_title: "저장된 커서 이미지를 찾을 수 없습니다.",
  missing_cursor_desc: "흔들면 기본 링으로 표시합니다. 이미지를 다시 골라 주세요.",

  legend_display_mode: "표시 방식",
  mode_shape: "도형",
  mode_emoji: "이모지",
  mode_image: "이미지",
  label_size: "크기",

  legend_shape: "도형",
  shape_ring: "링",
  shape_target: "과녁",
  shape_crosshair: "십자선",
  shape_arrow: "화살표",
  label_fill_color: "채우기 색상",
  label_fill_opacity: "채우기 불투명도",
  label_stroke_color: "외곽선 색상",
  label_stroke_width: "외곽선 두께",

  legend_emoji: "이모지",
  emoji_style_single: "하나 고정",
  emoji_style_cycle: "캐릭터 순환",
  label_emoji_custom: "직접 입력",
  emoji_note_default: "최대 16자. 비워 두면 🐶로 표시합니다.",
  emoji_note_empty: "<b>비어 있어 🐶로 표시합니다.</b> 다른 곳을 누르면 칸에 🐶가 다시 채워집니다.",
  label_cycle_order: "순환 순서",
  cycle_order_seq: "차례대로",
  cycle_order_rand: "무작위",
  label_cycle_when: "교체 시점",
  cycle_when_shake: "흔들 때마다",
  cycle_when_timer: "일정 간격마다",
  label_cycle_interval: "교체 간격",
  cycle_strip_note: "15종 3D 캐릭터가 흔들거나 일정 간격마다 바뀝니다. (미리보기를 클릭하면 다음 캐릭터를 볼 수 있습니다)",

  legend_image: "이미지",
  chip_cursor_filled: "현재 커서 이미지",
  chip_cursor_empty: "아직 고른 이미지가 없습니다",
  image_note:
    "PNG·WebP·GIF·JPG, 10MB 이하. 이 창에 파일을 끌어다 놓아도 됩니다.<br />누끼 따기는 사진의 배경을 자동으로 지우고 브러시로 다듬습니다.",

  legend_hotspot: "커서 기준점",
  hotspot_center: "가운데",
  hotspot_top_left: "좌상단",
  hotspot_note:
    "미리보기의 빨간 점이 실제 커서 끝 위치입니다. 화살표처럼 끝이 있는 그림은 좌상단을 고르세요.",

  legend_shake: "흔들기",
  label_sensitivity: "민감도",
  scale_hard: "세게 흔들어야 함",
  scale_easy: "살짝만 흔들어도 됨",
  label_hold_ms: "유지 시간",
  real_cursor_hide: "흔들 때 실제 커서 숨기기",
  real_cursor_show: "실제 커서 그대로 표시",

  legend_spotlight: "스포트라이트",
  label_shortcut: "단축키",
  label_radius: "반지름",
  label_dim: "어둡기",
  spotlight_note:
    "단축키를 누르면 커서 주변만 밝게 남기고 화면을 어둡게 합니다. 다시 누르거나 <kbd>Esc</kbd>, 화면을 클릭하면 꺼집니다.<br />예: <kbd>Ctrl+Alt+F</kbd> <kbd>Ctrl+Shift+F9</kbd> (단독 <kbd>Esc</kbd>는 끄기 전용이라 단축키로 지정할 수 없습니다.)",
  shortcut_err_title: "\"{wanted}\" 단축키를 등록할 수 없습니다.",
  shortcut_err_desc:
    "이전 단축키({prev})를 계속 사용합니다. 형식이 맞지 않거나 다른 앱이 쓰는 키일 수 있습니다.",

  legend_ripple: "클릭 효과",
  badge_win_only: "Windows 전용",
  ripple_on: "클릭할 때 물결 표시",
  ripple_off: "사용 안 함",
  label_ripple_buttons: "반응 버튼",
  ripple_btn_left: "왼쪽",
  ripple_btn_right: "오른쪽",
  ripple_btn_middle: "가운데(휠)",
  label_ripple_left_color: "왼쪽 클릭 색상",
  label_ripple_right_color: "오른쪽 클릭 색상",
  label_ripple_middle_color: "가운데 클릭 색상",
  ripple_note: "발표·화면 녹화 때 클릭 위치를 보여 줍니다.",

  legend_preset: "커서 프리셋",
  btn_preset_export: "프리셋 내보내기…",
  btn_preset_import: "프리셋 가져오기…",
  preset_note:
    "커서 모양·색·이모지·이미지를 .json 파일로 내보내거나 가져옵니다. 민감도·유지 시간·단축키·클릭 효과 등 환경 설정은 현재 PC 값을 유지합니다.",
  preset_filter_name: "Wobble 프리셋",

  // S3 펫 탭
  pet_state_idle: "대기",
  pet_state_walk: "걷기",
  pet_state_sit: "앉기",
  pet_state_sleep: "잠자기",
  pet_state_run: "달리기",
  pet_state_dash: "전력 질주",
  pet_state_cheer: "환호",
  pet_state_held: "잡힘",
  pet_state_dizzy: "흔들림",
  pet_state_land: "착지",
  pet_hint: "버튼을 눌러 동작을 미리 볼 수 있습니다. 실제 펫에는 영향이 없습니다.",

  legend_pet_display: "표시",
  pet_enabled: "펫 보이기",
  pet_follow_shake: "흔들면 커서 쪽으로 달려오기",
  pet_hide_fullscreen: "전체 화면 앱 실행 중에는 숨기기",

  legend_pet_char: "캐릭터",
  pet_cat: "고양이",
  pet_dog: "강아지",
  pet_rabbit: "토끼",
  pet_bear: "곰",
  pet_fox: "여우",
  pet_panda: "판다",
  pet_image: "내 이미지",
  chip_pet_filled: "현재 펫 이미지",
  chip_pet_empty: "아직 올린 이미지가 없습니다",
  pet_rights_note: "직접 권리를 가진 이미지만 사용하세요. 오른쪽을 바라보는 이미지가 자연스럽습니다.",
  label_pet_color: "털 색상",
  label_pet_speed: "걷기 속도",

  pet_tag_off: "펫 꺼짐 · 화면에 보이지 않음",
  pet_tag_empty: "이미지를 올리기 전까지 고양이",
  pet_tag_off_empty: "펫 꺼짐 · 이미지를 올리기 전까지 고양이",
  pet_tag_missing: "고양이로 대체 중",
  pet_tag_off_missing: "펫 꺼짐 · 고양이로 대체 중",
  pet_tag_preview_pro: "미리보기 전용 · 실제 펫은 고양이",
  pet_tag_off_preview_pro: "펫 꺼짐 · 미리보기 전용(고양이)",

  empty_pet_title: "아직 올린 이미지가 없습니다.",
  empty_pet_desc: "이미지를 올리기 전까지는 고양이로 표시합니다. 아래에서 이미지를 고르거나 사진 누끼를 따 보세요.",
  missing_pet_title: "저장된 펫 이미지를 찾을 수 없습니다.",
  missing_pet_desc: "고양이로 표시하고 있습니다. 이미지를 다시 올려 주세요.",

  // S4 드롭 막
  drop_title_cursor: "여기에 놓아 커서 이미지로 사용",
  drop_title_pet: "여기에 놓아 펫 이미지로 사용",
  drop_hint: "PNG, WebP, GIF, JPG · 10MB 이하",
  drop_use_title: "그대로 사용",
  drop_use_cursor: "이미지를 커서로 바로 지정",
  drop_use_pet: "이미지를 펫으로 바로 지정",
  drop_cutout_title: "누끼 따서 사용",
  drop_cutout_desc: "배경을 지우고 다듬기",

  // S5 누끼 편집 창
  cutout_title: "사진 누끼 따기",
  cutout_target_cursor: "커서 이미지",
  cutout_target_pet: "펫 이미지",
  cutout_loading: "배경을 지우는 중입니다…",
  cutout_status_loading: "배경을 지우는 중입니다… (처음에는 모델을 불러오느라 몇 초 걸립니다)",
  cutout_status_ready: "지우개·복원 브러시로 가장자리를 다듬은 뒤 적용을 누르세요.",
  cutout_status_failed: "자동 누끼에 실패했습니다. 브러시로 직접 지워 주세요.",
  cutout_tool_erase: "지우개",
  cutout_tool_restore: "복원",
  cutout_brush_aria: "브러시",
  cutout_brush_size: "브러시 크기",
  cutout_undo: "되돌리기",
  cutout_redo: "다시 실행",
  cutout_retry: "자동 누끼 다시",
  cutout_empty_err: "남은 영역이 없습니다. 복원 브러시로 되살려 주세요.",
  cutout_export_err: "이미지를 만들지 못했습니다.",
  cutout_export_desc: "다시 적용을 눌러 보세요. 계속되면 다른 사진으로 시도해 주세요.",

  // S10 Pro / 정보 탭
  legend_language: "언어",
  label_language: "표시 언어",
  lang_auto: "자동 (시스템)",
  lang_ko: "한국어",
  lang_en: "English",
  lang_note: "\"자동\"은 Windows 표시 언어에 따라 한국어 또는 영어로 표시합니다.",

  legend_pro_license: "Wobble Pro & 라이선스",
  plan_free_title: "Wobble Free 사용 중",
  plan_free_desc:
    "핵심 커서 찾기·스포트라이트·좌클릭 물결·고양이 펫은 영구 무료입니다. 7일 무료 체험 또는 Pro 라이선스(가격 정책 추후 확정 · 현재 AI 펫 미리보기 제공)로 모든 기능을 사용해 보세요.",
  plan_trial_title: "Wobble Pro 무료 체험 중 · {days}일 남음",
  plan_trial_desc:
    "AI 누끼, 15종 캐릭터 순환, 펫 6종, 멀티 클릭 물결, 프리셋, 누룽이 아이콘 4종을 모두 사용할 수 있습니다.",
  plan_trial_bar: "체험 기간 {used}/7일 경과 ({days}일 남음)",
  plan_expired_title: "무료 체험이 만료되었습니다",
  plan_expired_desc:
    "기존 설정값은 안전하게 보존되며 Free 기본값으로 동작합니다. 라이선스 키를 활성화하면 즉시 복원됩니다.",
  plan_pro_title: "Wobble Pro 영구 라이선스",
  plan_pro_desc: "주문 ID: {id} · 개인 최대 {seats}대 기기 · 오프라인 인증됨",
  btn_start_trial: "7일 무료 체험 시작",
  btn_buy_pro: "Pro 구매 안내",
  label_license_key: "라이선스 키",
  btn_activate: "활성화",
  btn_deactivate: "라이선스 해제",
  deactivate_confirm_title: "이 PC의 라이선스 키를 해제할까요?",
  deactivate_confirm_desc: "설정 파일의 Pro 선호값은 그대로 보존되며, 언제든 같은 키를 다시 입력해 복원할 수 있습니다.",
  btn_confirm_deactivate: "해제 확인",
  license_note: "인터넷 연결 없이 내장 공개키로 즉시 검증 · 개인 최대 3대 기기 · 개인정보 미전송",

  legend_app_icon: "앱 아이콘",
  icon_n2: "뒤돌아보는 누룽이",
  icon_n2a: "헤헤 누룽이 (기본)",
  icon_n2b: "붕붕 꼬리",
  icon_n2c: "옷 입은 누룽이",

  legend_about: "정보 및 약관",
  about_summary: "Windows 10/11 (64-bit) · 오프라인 우선 · 무텔레메트리",
  btn_notices: "오픈소스 라이선스 보기",
  notices_title: "오픈소스 라이선스 고지",
  about_privacy: "개인정보: 사용 데이터·이미지·기기 정보를 외부 서버로 전송하지 않습니다.",
  about_rights: "이미지 권리: 직접 권리를 가진 이미지만 사용하세요.",
  about_legal:
    "라이선스 & 고지: Pro는 1회 구매 영구 라이선스(개인 최대 3대)입니다. Wobble은 Microsoft PowerToys와 관련 없는 독립 프로젝트입니다.",

  // 오류·전환·성공 알림 (E1~E13, S-1~S-3)
  err_size: "이미지는 10MB 이하여야 합니다.",
  err_ext: "PNG, WebP, GIF, JPG 이미지만 사용할 수 있습니다.",
  err_corrupt: "이미지 파일이 손상되었거나 형식이 맞지 않습니다.",
  err_img_load: "이미지를 불러오지 못했습니다.",
  err_keep_cursor: "기존 커서 이미지를 그대로 씁니다.",
  err_keep_pet: "기존 펫 이미지를 그대로 씁니다.",
  err_smaller: "더 작은 파일을 골라 주세요.",

  e10_title: "Pro 전용 기능입니다.",
  e10_desc: "미리보기에서 확인할 수 있지만, 실제 화면 적용에는 Pro 또는 7일 무료 체험이 필요합니다.",
  e10_action_trial: "7일 무료 체험 시작",
  e10_action_pro: "Pro 탭 열기",

  e11_title: "유효하지 않은 라이선스 키입니다.",
  e11_desc: "WOB1.로 시작하는 전체 라이선스 키를 공백이나 누락 없이 붙여 넣었는지 확인해 주세요. 기존 설정은 유지됩니다.",

  e12_import_title: "프리셋을 불러오지 못했습니다.",
  e12_export_title: "프리셋을 저장하지 못했습니다.",
  e12_desc: "16MB 이하의 올바른 Wobble 커서 프리셋(.json) 파일인지 확인해 주세요. 기존 커서 설정은 유지됩니다.",

  e13_title: "무료 체험이 만료되었습니다.",
  e13_desc: "Pro 기능은 안전하게 Free 기본값으로 동작하며, 기존 설정은 보존됩니다. 라이선스 키를 활성화하면 즉시 복원됩니다.",

  s1_cursor_img: "이미지를 커서로 적용했습니다.",
  s1_cursor_cutout: "누끼 이미지를 커서로 적용했습니다.",
  s1_pet_img: "이미지를 펫으로 적용했습니다.",
  s1_pet_cutout: "누끼 이미지를 펫으로 적용했습니다.",
  s2_pro_activated: "Pro 라이선스가 활성화되었습니다.",
  s2_trial_started: "7일 Pro 무료 체험을 시작했습니다.",
  s2_deactivated: "라이선스가 해제되었습니다.",
  s3_exported: "커서 프리셋을 저장했습니다.",
  s3_imported: "커서 프리셋을 불러왔습니다.",

  // 펫 액세서리 & 포모도로 설정
  label_pet_accessory: "액세서리",
  pet_acc_none: "없음",
  pet_acc_glasses: "안경",
  pet_acc_beret: "베레모",
  pet_acc_muffler: "머플러",
  pet_acc_headset: "헤드셋",
  legend_pet_pomodoro: "포모도로 타이머",
  label_pomodoro_work: "집중 시간",
  label_pomodoro_break: "휴식 시간",

  // AI 펫 어시스턴트 설정
  legend_ai_settings: "AI 펫 어시스턴트",
  label_ai_provider: "AI 프로바이더",
  ai_provider_gemini: "Gemini",
  ai_provider_openai: "OpenAI",
  ai_provider_claude: "Claude",
  ai_provider_ollama: "Ollama (로컬)",
  label_ai_api_key: "API 키",
  ai_api_key_placeholder: "API 키를 입력하세요",
  ai_api_key_toggle: "API 키 표시/숨기기",
  label_ai_model: "모델명",
  ai_model_placeholder: "비워 두면 기본 모델 사용 ({model})",
  label_ai_base_url: "로컬 URL",
  ai_base_url_placeholder: "http://localhost:11434",
  btn_ai_test: "연결 테스트",
  btn_ai_save: "AI 설정 저장",
  label_ai_bubble_shortcut: "말풍선 단축키",
  ai_bubble_shortcut_note: "어디서나 AI 펫 말풍선을 여닫는 전역 단축키입니다. 예: <kbd>Ctrl+Alt+A</kbd>",
  label_ai_note_file_path: "노트 파일 경로",
  ai_note_file_placeholder: "비워 두면 문서 폴더(Wobble_Notes.md)에 저장",
  btn_browse: "찾아보기…",
  ai_note_file_note: "말풍선의 '노트에 기입' 버튼으로 정리 내용을 이어쓸 Markdown(.md) 파일 경로입니다.",
  ai_note_filter_md: "Markdown 노트",
  ai_note: "API 키는 이 PC에만 저장되며, AI 요청 시에만 선택한 프로바이더로 직접 전송됩니다.",
  ai_dpapi_note: "API 키는 Windows DPAPI로 암호화되어 이 PC에만 안전하게 보관되며, AI 요청 시에만 선택한 프로바이더로 직접 전송됩니다.",
  ai_test_testing: "연결 확인 중…",
  ai_test_ok: "연결 성공 ({result})",
  ai_models_loaded_ok: "연결 성공 · 사용 가능 모델 {count}개를 불러왔습니다. ({result})",
  ai_models_loaded_warn: "API 키 확인 완료 (모델 {count}개). 현재 모델 응답 실패: {detail}",
  ai_model_select_placeholder: "사용 가능한 모델 선택 ({count}개)…",
  ai_saved: "AI 설정을 저장했습니다.",

  // v0.4 AI 펫 탭: 로컬 가치 카운터, 역할/커스텀 스킬, 웰니스 리마인더
  legend_usage_stats: "Wobble과 함께한 기록",
  stats_headline: "Wobble이 지금까지 {count}번 도와줬어요",
  stats_ai_helps: "AI 도움",
  stats_pomodoros: "포모도로 완료",
  stats_todos_done: "할 일 완료",
  stats_unit_times: "회",
  stats_unit_sessions: "세션",
  stats_unit_items: "개",
  stats_privacy_note: "모든 기록은 이 PC에만 저장되며 외부 서버로 전송되지 않습니다.",
  legend_ai_roles_skills: "AI 역할 & 커스텀 스킬",
  label_ai_default_role: "기본 AI 역할",
  label_custom_skills: "커스텀 퀵 스킬 (최대 4개)",
  skill_label_placeholder: "스킬 이름 (1~20자)",
  skill_prompt_placeholder: "프롬프트 (1~500자)",
  btn_add_skill: "+ 스킬 추가",
  btn_delete: "삭제",
  legend_wellness: "웰니스 리마인더",
  label_wellness_interval: "휴식 알림 주기",
  wellness_off: "끄기",
  wellness_30: "30분",
  wellness_45: "45분",
  wellness_60: "60분",
  wellness_note: "기본값은 꺼짐입니다. 전체 화면 앱 실행 중에는 알림을 띄우지 않습니다.",

  // pet-bubble 플로팅 AI 동반자
  bubble_title: "Wobble AI",
  bubble_btn_new_chat: "새 대화",
  bubble_quick_pin: "창 고정 (다른 창을 클릭해도 닫히지 않음)",
  bubble_pin_off: "📌 고정",
  bubble_pin_on: "📌 고정됨",
  bubble_quick_pause_on: "커서 효과 일시정지",
  bubble_quick_pause_off: "커서 효과 재개",
  bubble_quick_spotlight: "스포트라이트 토글",
  bubble_quick_pomo_start: "포모도로 시작",
  bubble_quick_pomo_pause: "포모도로 일시정지",
  bubble_quick_pomo_reset: "포모도로 리셋",
  bubble_quick_settings: "설정 열기",
  bubble_quick_close: "닫기 (Esc)",
  bubble_target_select: "캡처 대상 선택",
  bubble_target_active: "현재 활성 창 (자동)",
  bubble_btn_capture: "캡처",
  bubble_btn_region: "✂️ 영역 지정",
  bubble_btn_select_region_window: "🎯 화면/창 선택",
  bubble_btn_current_screen: "📷 현재 화면",
  region_hover_hint: "{title} · {w}×{h} · 클릭: 창 캡처 / 드래그: 영역 지정",
  bubble_preview_clear: "첨부 이미지 해제",
  bubble_capturing: "캡처 중…",
  bubble_btn_screen: "이 화면 봐줘",
  bubble_chip_translate: "번역",
  bubble_chip_summarize: "3줄 요약",
  bubble_chip_explain_error: "에러 해석",
  bubble_chip_polish: "문장 다듬기",
  bubble_chip_organize: "정리하기",
  bubble_role_aria: "AI 역할",
  role_general: "일반",
  role_dev: "개발",
  role_writer: "문서",
  role_tutor: "학습",
  role_coach: "코치",
  bubble_custom_skill_setup: "+ 커스텀 스킬 설정",
  bubble_todo_title: "오늘의 할 일",
  bubble_todo_count: "{done}/{total}",
  bubble_todo_empty_count: "0개",
  bubble_todo_placeholder: "할 일 추가 (Enter)…",
  bubble_todo_add: "추가",
  bubble_todo_summary: "✨ AI 하루 요약/회고",
  bubble_todo_summary_prompt: "오늘 완료한 할 일과 집중 세션을 바탕으로 따뜻한 하루 회고와 내일을 위한 짧은 제안을 해줘.",
  bubble_todo_done_aria: "{text} 완료",
  bubble_todo_delete_aria: "{text} 삭제",
  bubble_thinking: "생각하는 중…",
  bubble_empty_hint: "화면을 보거나 클립보드의 글을 바로 도와드릴게요!",
  bubble_empty_hint_free: "화면을 보거나 클립보드의 글을 바로 도와드릴게요! (1:1 단발성 질문 모드)",
  bubble_empty_hint_pro: "화면을 보거나 대화를 이어가 보세요. 최근 6턴의 맥락을 기억합니다.",
  bubble_btn_copy: "복사",
  bubble_copied: "복사됨!",
  bubble_code_copy_aria: "코드 복사",
  bubble_code_copied: "✓ 복사됨",
  bubble_btn_save_note: "📝 노트에 기입",
  bubble_note_saved: "노트에 저장했습니다: {path}",
  s6_note_saved: "Wobble_Notes.md에 저장했습니다.",
  bubble_btn_open_settings: "AI 설정 열기",
  bubble_attach_screen: "화면 첨부",
  bubble_input_aria: "AI에게 질문 입력",
  bubble_input_placeholder: "무엇이든 물어보세요… (Shift+Enter 줄바꿈)",
  bubble_btn_send: "전송",
  bubble_user_label: "나",
  bubble_assistant_label: "Wobble",
  bubble_pomo_focus_done: "집중 완료! ({sessions}회째) 잠깐 스트레칭하고 {break_min}분 쉬어요 ☕",
  bubble_pomo_break_done: "휴식 끝! 다시 집중해 볼까요? 💪",
  bubble_wellness_msg: "잠깐 물 한 잔 마시고 눈을 쉬어 볼까요?",
  bubble_wellness_ok: "확인",
  bubble_wellness_snooze: "10분 뒤",
  bubble_e10_desc: "다턴 대화, 전문 역할, 커스텀 스킬, AI 하루 회고, 웰니스 알림은 Pro 또는 7일 무료 체험에서 사용할 수 있습니다.",

  // AI & 화면 캡처 에러 (E14~E19)
  e14_title: "AI API 키가 설정되지 않았습니다.",
  e14_desc: "설정 > AI 펫 탭의 AI 펫 어시스턴트에서 API 키를 입력하거나 로컬 Ollama를 선택해 주세요.",
  e15_title: "클립보드가 비어 있습니다.",
  e15_desc: "먼저 번역·요약·해석할 텍스트를 복사(Ctrl+C)한 뒤 다시 눌러 주세요.",
  e16_title: "AI 요청에 실패했습니다.",
  e16_desc: "네트워크 상태나 API 키·모델명·로컬 서버 실행 여부를 확인해 주세요. ({detail})",
  e17_title: "화면을 캡처하지 못했습니다.",
  e17_desc: "잠시 후 다시 시도해 주세요. ({detail})",
  e18_title: "AI 응답이 차단되었거나 중단되었습니다.",
  e18_desc: "입력 내용이나 안전 정책에 의해 응답이 중단되었습니다. 표현을 바꿔 다시 시도해 주세요.",
  e19_title: "입력 형식을 확인해 주세요.",
  e19_skill_max: "커스텀 스킬은 최대 4개까지 등록할 수 있습니다.",
  e19_skill_empty: "스킬 이름(1~20자)과 프롬프트(1~500자)를 모두 입력해 주세요.",
  e19_todo_max: "할 일은 최대 30개까지 추가할 수 있습니다.",
  e19_todo_empty: "할 일 내용을 입력해 주세요 (최대 120자).",
};

const EN: Record<keyof typeof KO, string> = {
  window_title: "Wobble Settings",
  tab_cursor: "Cursor",
  tab_pet: "Pet",
  tab_ai: "AI Pet",
  tab_pro: "Pro & About",
  tabs_aria: "Settings Sections",
  pro_badge: "PRO",

  plan_pill_free: "Free",
  plan_pill_trial: "Trial D-{days}",
  plan_pill_expired: "Expired",
  plan_pill_pro: "Pro",

  save_idle: "Changes auto-save",
  save_saving: "Saving…",
  save_saved: "Saved",
  save_error: "Could not save settings. Please try again in a moment.",
  btn_close: "Close",
  btn_ok: "OK",
  btn_cancel: "Cancel",
  btn_apply: "Apply",
  btn_pick_image: "Choose Image…",
  btn_pick_cutout: "Remove Background…",

  firstrun_title: "Wobble is running",
  firstrun_desc:
    "Closing this window keeps Wobble active in the system tray. Shake your mouse left and right quickly to try it.",

  cursor_empty_title: "No image chosen yet",
  cursor_empty_desc:
    "Choose an image on the right or drag and drop one here. Until then, shaking shows the default ring.",
  cursor_hint: "Shake your mouse left and right quickly to see it live.",
  hotspot_title: "Actual cursor tip",
  tag_preview_ring: "Preview only · Default ring on desktop",
  tag_preview_emoji: "Preview only · Single emoji on desktop",
  tag_fallback_ring: "Using default ring",
  missing_cursor_title: "Saved cursor image could not be found.",
  missing_cursor_desc: "Shaking shows the default ring. Please choose an image again.",

  legend_display_mode: "Display Mode",
  mode_shape: "Shape",
  mode_emoji: "Emoji",
  mode_image: "Image",
  label_size: "Size",

  legend_shape: "Shape",
  shape_ring: "Ring",
  shape_target: "Target",
  shape_crosshair: "Crosshair",
  shape_arrow: "Arrow",
  label_fill_color: "Fill Color",
  label_fill_opacity: "Fill Opacity",
  label_stroke_color: "Stroke Color",
  label_stroke_width: "Stroke Width",

  legend_emoji: "Emoji",
  emoji_style_single: "Single Emoji",
  emoji_style_cycle: "Character Cycle",
  label_emoji_custom: "Custom Input",
  emoji_note_default: "Up to 16 chars. Leave empty to show 🐶.",
  emoji_note_empty: "<b>Empty — showing 🐶.</b> Focus out to refill 🐶 in the field.",
  label_cycle_order: "Order",
  cycle_order_seq: "In Order",
  cycle_order_rand: "Random",
  label_cycle_when: "Switch On",
  cycle_when_shake: "On Shake",
  cycle_when_timer: "By Timer",
  label_cycle_interval: "Interval",
  cycle_strip_note: "15 3D characters rotate on shake or timer. (Click the preview to step through)",

  legend_image: "Image",
  chip_cursor_filled: "Current cursor image",
  chip_cursor_empty: "No image selected yet",
  image_note:
    "PNG, WebP, GIF, or JPG up to 10MB. You can also drop a file onto this window.<br />Background removal runs offline and lets you refine edges with brushes.",

  legend_hotspot: "Cursor Hotspot",
  hotspot_center: "Center",
  hotspot_top_left: "Top-Left",
  hotspot_note:
    "The red dot shows the actual pointer tip. Choose Top-Left for arrow-shaped images.",

  legend_shake: "Shake Detection",
  label_sensitivity: "Sensitivity",
  scale_hard: "Harder shake",
  scale_easy: "Lighter shake",
  label_hold_ms: "Hold Duration",
  real_cursor_hide: "Hide real cursor while enlarged",
  real_cursor_show: "Keep real cursor visible",

  legend_spotlight: "Spotlight",
  label_shortcut: "Shortcut",
  label_radius: "Radius",
  label_dim: "Dimming",
  spotlight_note:
    "Highlights around your cursor and dims the screen. Press again, <kbd>Esc</kbd>, or click anywhere to dismiss.<br />Examples: <kbd>Ctrl+Alt+F</kbd> <kbd>Ctrl+Shift+F9</kbd> (Standalone <kbd>Esc</kbd> is reserved for dismissing.)",
  shortcut_err_title: "Could not register shortcut \"{wanted}\".",
  shortcut_err_desc:
    "Keeping previous shortcut ({prev}). Check the format or try a key not used by another app.",

  legend_ripple: "Click Effects",
  badge_win_only: "Windows only",
  ripple_on: "Show Ripple",
  ripple_off: "Off",
  label_ripple_buttons: "Buttons",
  ripple_btn_left: "Left",
  ripple_btn_right: "Right",
  ripple_btn_middle: "Middle (Wheel)",
  label_ripple_left_color: "Left-click Color",
  label_ripple_right_color: "Right-click Color",
  label_ripple_middle_color: "Middle-click Color",
  ripple_note: "Shows click rings during presentations and screen recordings.",

  legend_preset: "Cursor Presets",
  btn_preset_export: "Export Preset…",
  btn_preset_import: "Import Preset…",
  preset_note:
    "Export or import cursor shape, colors, emoji, and image as a .json file. Sensitivity, hold duration, shortcut, and click effects keep your current PC settings.",
  preset_filter_name: "Wobble Preset",

  pet_state_idle: "Idle",
  pet_state_walk: "Walk",
  pet_state_sit: "Sit",
  pet_state_sleep: "Sleep",
  pet_state_run: "Run",
  pet_state_dash: "Dash",
  pet_state_cheer: "Cheer",
  pet_state_held: "Held",
  pet_state_dizzy: "Dizzy",
  pet_state_land: "Land",
  pet_hint: "Click a state to preview animations without affecting your desktop pet.",

  legend_pet_display: "Display",
  pet_enabled: "Show Pet",
  pet_follow_shake: "Run toward cursor on shake",
  pet_hide_fullscreen: "Hide during fullscreen apps",

  legend_pet_char: "Character",
  pet_cat: "Cat",
  pet_dog: "Dog",
  pet_rabbit: "Rabbit",
  pet_bear: "Bear",
  pet_fox: "Fox",
  pet_panda: "Panda",
  pet_image: "My Image",
  chip_pet_filled: "Current pet image",
  chip_pet_empty: "No custom image uploaded yet",
  pet_rights_note: "Use only images you have rights to. Right-facing photos look most natural.",
  label_pet_color: "Fur Color",
  label_pet_speed: "Walk Speed",

  pet_tag_off: "Pet off · Hidden on desktop",
  pet_tag_empty: "Cat shown until image uploaded",
  pet_tag_off_empty: "Pet off · Cat until image uploaded",
  pet_tag_missing: "Using Cat fallback",
  pet_tag_off_missing: "Pet off · Using Cat fallback",
  pet_tag_preview_pro: "Preview only · Cat on desktop",
  pet_tag_off_preview_pro: "Pet off · Preview only (Cat)",

  empty_pet_title: "No custom image uploaded yet.",
  empty_pet_desc: "Cat is shown until you upload an image. Choose a file or remove a photo background below.",
  missing_pet_title: "Saved pet image could not be found.",
  missing_pet_desc: "Showing Cat instead. Please upload your image again.",

  drop_title_cursor: "Drop to use as cursor image",
  drop_title_pet: "Drop to use as pet image",
  drop_hint: "PNG, WebP, GIF, JPG · 10MB or less",
  drop_use_title: "Use As-Is",
  drop_use_cursor: "Apply directly to cursor",
  drop_use_pet: "Apply directly to pet",
  drop_cutout_title: "Remove Background",
  drop_cutout_desc: "Auto-cutout & refine with brush",

  cutout_title: "Background Cutout",
  cutout_target_cursor: "Cursor Image",
  cutout_target_pet: "Pet Image",
  cutout_loading: "Removing background…",
  cutout_status_loading: "Removing background… (First run loads the offline AI model)",
  cutout_status_ready: "Refine edges with Erase / Restore brushes, then click Apply.",
  cutout_status_failed: "Auto-cutout failed. Use the brush to erase manually.",
  cutout_tool_erase: "Erase",
  cutout_tool_restore: "Restore",
  cutout_brush_aria: "Brush",
  cutout_brush_size: "Brush Size",
  cutout_undo: "Undo",
  cutout_redo: "Redo",
  cutout_retry: "Auto Cutout Again",
  cutout_empty_err: "Nothing left to keep. Use the Restore brush to bring back part of the image.",
  cutout_export_err: "Could not export the cutout image.",
  cutout_export_desc: "Try clicking Apply again, or test another photo.",

  legend_language: "Language",
  label_language: "Display Language",
  lang_auto: "Auto (OS)",
  lang_ko: "한국어",
  lang_en: "English",
  lang_note: "\"Auto\" follows your Windows UI language (Korean or English).",

  legend_pro_license: "Wobble Pro & License",
  plan_free_title: "Using Wobble Free",
  plan_free_desc:
    "Core shake-to-find, spotlight, left-click ripple, and Cat pet are free forever. Try the 7-day free trial or unlock Pro (pricing TBD · AI Pet preview included).",
  plan_trial_title: "Wobble Pro Free Trial · {days} days left",
  plan_trial_desc:
    "Enjoy AI cutout, 15 character cycle, all 6 pets, multi-button ripple, presets, and 4 Nurungi icons.",
  plan_trial_bar: "{used}/7 days elapsed ({days} days left)",
  plan_expired_title: "Your free trial has expired",
  plan_expired_desc:
    "Your saved Pro settings remain intact while falling back safely to Free defaults. Activate a license key to restore them.",
  plan_pro_title: "Wobble Pro Perpetual License",
  plan_pro_desc: "Order ID: {id} · Up to {seats} personal devices · Verified offline",
  btn_start_trial: "Start 7-Day Free Trial",
  btn_buy_pro: "Get Wobble Pro",
  label_license_key: "License Key",
  btn_activate: "Activate",
  btn_deactivate: "Deactivate",
  deactivate_confirm_title: "Deactivate the license key on this PC?",
  deactivate_confirm_desc: "Your saved Pro preferences stay intact and can be restored anytime by re-entering your key.",
  btn_confirm_deactivate: "Confirm Deactivation",
  license_note: "Verified offline with embedded public key · Up to 3 devices · Zero telemetry",

  legend_app_icon: "App Icon",
  icon_n2: "Peek Nurungi",
  icon_n2a: "Happy Nurungi (Default)",
  icon_n2b: "Wagging Tail",
  icon_n2c: "Cozy Nurungi",

  legend_about: "About & Legal",
  about_summary: "Windows 10/11 (64-bit) · Offline-First · Zero Telemetry",
  btn_notices: "View Open-Source Licenses",
  notices_title: "Third-Party Open-Source Notices",
  about_privacy: "Privacy: Wobble never transmits usage data, images, or device info.",
  about_rights: "Image Rights: Use only images you own or have permission to use.",
  about_legal:
    "License & Notice: Pro is a one-time perpetual license (up to 3 PCs). Wobble is an independent project not affiliated with Microsoft PowerToys.",

  err_size: "Images must be 10MB or less.",
  err_ext: "Only PNG, WebP, GIF, and JPG images are supported.",
  err_corrupt: "The image file appears corrupted or invalid.",
  err_img_load: "Could not load the image.",
  err_keep_cursor: "Your existing cursor image remains unchanged.",
  err_keep_pet: "Your existing pet image remains unchanged.",
  err_smaller: "Please choose a smaller file.",

  e10_title: "This is a Pro feature.",
  e10_desc: "You can preview it here, but applying it on desktop requires Pro or the 7-day free trial.",
  e10_action_trial: "Start 7-Day Free Trial",
  e10_action_pro: "Open Pro Tab",

  e11_title: "Invalid license key.",
  e11_desc:
    "Make sure you pasted the complete key starting with WOB1. without missing characters. Your current settings remain unchanged.",

  e12_import_title: "Could not import preset.",
  e12_export_title: "Could not export preset.",
  e12_desc:
    "Check that the file is a valid Wobble cursor preset (.json) under 16MB. Your current cursor settings remain unchanged.",

  e13_title: "Your free trial has expired.",
  e13_desc:
    "Pro features safely fall back to Free defaults while your saved settings stay intact. Activate a license key to restore them.",

  s1_cursor_img: "Applied image to cursor.",
  s1_cursor_cutout: "Applied cutout image to cursor.",
  s1_pet_img: "Applied image to pet.",
  s1_pet_cutout: "Applied cutout image to pet.",
  s2_pro_activated: "Pro license activated.",
  s2_trial_started: "7-day Pro free trial started.",
  s2_deactivated: "License deactivated.",
  s3_exported: "Cursor preset exported.",
  s3_imported: "Cursor preset imported.",

  label_pet_accessory: "Accessory",
  pet_acc_none: "None",
  pet_acc_glasses: "Glasses",
  pet_acc_beret: "Beret",
  pet_acc_muffler: "Muffler",
  pet_acc_headset: "Headset",
  legend_pet_pomodoro: "Pomodoro Timer",
  label_pomodoro_work: "Focus Duration",
  label_pomodoro_break: "Break Duration",

  legend_ai_settings: "AI Pet Assistant",
  label_ai_provider: "AI Provider",
  ai_provider_gemini: "Gemini",
  ai_provider_openai: "OpenAI",
  ai_provider_claude: "Claude",
  ai_provider_ollama: "Ollama (Local)",
  label_ai_api_key: "API Key",
  ai_api_key_placeholder: "Enter your API key",
  ai_api_key_toggle: "Show/hide API key",
  label_ai_model: "Model",
  ai_model_placeholder: "Leave blank for default ({model})",
  label_ai_base_url: "Base URL",
  ai_base_url_placeholder: "http://localhost:11434",
  btn_ai_test: "Test Connection",
  btn_ai_save: "Save AI Settings",
  label_ai_bubble_shortcut: "Bubble Shortcut",
  ai_bubble_shortcut_note: "Global shortcut to toggle the AI pet bubble anywhere. Example: <kbd>Ctrl+Alt+A</kbd>",
  label_ai_note_file_path: "Note File Path",
  ai_note_file_placeholder: "Leave blank for Documents/Wobble_Notes.md",
  btn_browse: "Browse…",
  ai_note_file_note: "Markdown (.md) file where 'Save to Note' appends organized summaries.",
  ai_note_filter_md: "Markdown Note",
  ai_note: "Your API key stays on this PC and is sent only to your chosen provider when you ask.",
  ai_dpapi_note: "API keys are encrypted with Windows DPAPI on this PC and sent only to your chosen provider when you ask.",
  ai_test_testing: "Testing connection…",
  ai_test_ok: "Connected ({result})",
  ai_models_loaded_ok: "Connected · Loaded {count} available models. ({result})",
  ai_models_loaded_warn: "API key verified ({count} models). Selected model failed: {detail}",
  ai_model_select_placeholder: "Choose an available model ({count})…",
  ai_saved: "AI settings saved.",

  legend_usage_stats: "Your Wobble Impact",
  stats_headline: "Wobble has helped you {count} times so far",
  stats_ai_helps: "AI Helps",
  stats_pomodoros: "Pomodoros",
  stats_todos_done: "Todos Done",
  stats_unit_times: "",
  stats_unit_sessions: "",
  stats_unit_items: "",
  stats_privacy_note: "All stats stay on this PC and are never sent to external servers.",
  legend_ai_roles_skills: "AI Role & Custom Skills",
  label_ai_default_role: "Default AI Role",
  label_custom_skills: "Custom Quick Skills (max 4)",
  skill_label_placeholder: "Skill name (1–20 chars)",
  skill_prompt_placeholder: "Prompt (1–500 chars)",
  btn_add_skill: "+ Add Skill",
  btn_delete: "Delete",
  legend_wellness: "Wellness Reminder",
  label_wellness_interval: "Reminder Interval",
  wellness_off: "Off",
  wellness_30: "30m",
  wellness_45: "45m",
  wellness_60: "60m",
  wellness_note: "Off by default. Reminders are suppressed while a fullscreen app is active.",

  bubble_title: "Wobble AI",
  bubble_btn_new_chat: "New Chat",
  bubble_quick_pin: "Pin window (stay open on blur)",
  bubble_pin_off: "📌 Pin",
  bubble_pin_on: "📌 Pinned",
  bubble_quick_pause_on: "Pause cursor effects",
  bubble_quick_pause_off: "Resume cursor effects",
  bubble_quick_spotlight: "Toggle spotlight",
  bubble_quick_pomo_start: "Start Pomodoro",
  bubble_quick_pomo_pause: "Pause Pomodoro",
  bubble_quick_pomo_reset: "Reset Pomodoro",
  bubble_quick_settings: "Open Settings",
  bubble_quick_close: "Close (Esc)",
  bubble_target_select: "Select capture target",
  bubble_target_active: "Active Window (Auto)",
  bubble_btn_capture: "Capture",
  bubble_btn_region: "✂️ Region",
  bubble_btn_select_region_window: "🎯 Select Screen / Window",
  bubble_btn_current_screen: "📷 Current Screen",
  region_hover_hint: "{title} · {w}×{h} · Click: Capture window / Drag: Select region",
  bubble_preview_clear: "Remove attached image",
  bubble_capturing: "Capturing…",
  bubble_btn_screen: "Analyze this screen",
  bubble_chip_translate: "Translate",
  bubble_chip_summarize: "3-line summary",
  bubble_chip_explain_error: "Explain error",
  bubble_chip_polish: "Polish text",
  bubble_chip_organize: "Organize",
  bubble_role_aria: "AI Role",
  role_general: "General",
  role_dev: "Dev",
  role_writer: "Writer",
  role_tutor: "Tutor",
  role_coach: "Coach",
  bubble_custom_skill_setup: "+ Set up custom skills",
  bubble_todo_title: "Quick Todo",
  bubble_todo_count: "{done}/{total}",
  bubble_todo_empty_count: "0",
  bubble_todo_placeholder: "Add a todo (Enter)…",
  bubble_todo_add: "Add",
  bubble_todo_summary: "✨ AI Daily Summary",
  bubble_todo_summary_prompt: "Based on my completed todos and focus sessions today, give me a warm daily reflection and a brief suggestion for tomorrow.",
  bubble_todo_done_aria: "Complete {text}",
  bubble_todo_delete_aria: "Delete {text}",
  bubble_thinking: "Thinking…",
  bubble_empty_hint: "I can analyze your screen or help with text on your clipboard!",
  bubble_empty_hint_free: "I can analyze your screen or help with text on your clipboard! (1:1 single-turn mode)",
  bubble_empty_hint_pro: "Analyze your screen or keep chatting. I remember up to 6 turns of context.",
  bubble_btn_copy: "Copy",
  bubble_copied: "Copied!",
  bubble_code_copy_aria: "Copy code",
  bubble_code_copied: "✓ Copied",
  bubble_btn_save_note: "📝 Save to Note",
  bubble_note_saved: "Saved to note: {path}",
  s6_note_saved: "Saved to Wobble_Notes.md.",
  bubble_btn_open_settings: "Open AI Settings",
  bubble_attach_screen: "Attach screen",
  bubble_input_aria: "Ask AI",
  bubble_input_placeholder: "Ask anything… (Shift+Enter for new line)",
  bubble_btn_send: "Send",
  bubble_user_label: "You",
  bubble_assistant_label: "Wobble",
  bubble_pomo_focus_done: "Focus complete! (#{sessions}) Stretch a bit and take a {break_min}-min break ☕",
  bubble_pomo_break_done: "Break is over! Ready to focus again? 💪",
  bubble_wellness_msg: "Time for a quick sip of water and an eye break!",
  bubble_wellness_ok: "Got it",
  bubble_wellness_snooze: "In 10m",
  bubble_e10_desc: "Multi-turn chat, specialist roles, custom skills, AI daily summary, and wellness reminders are available in Pro or the 7-day free trial.",

  e14_title: "AI API key is not configured.",
  e14_desc: "Enter your API key or choose local Ollama in Settings > AI Pet > AI Pet Assistant.",
  e15_title: "Clipboard is empty.",
  e15_desc: "Copy (Ctrl+C) the text you want to process first, then try again.",
  e16_title: "AI request failed.",
  e16_desc: "Check your network, API key, model name, or local server status. ({detail})",
  e17_title: "Could not capture the screen.",
  e17_desc: "Please try again in a moment. ({detail})",
  e18_title: "AI response was blocked or interrupted.",
  e18_desc: "The response was stopped by safety filters or interrupted. Try rephrasing your prompt.",
  e19_title: "Please check your input.",
  e19_skill_max: "You can register up to 4 custom skills.",
  e19_skill_empty: "Please enter both a skill label (1–20 chars) and prompt (1–500 chars).",
  e19_todo_max: "You can add up to 30 todos.",
  e19_todo_empty: "Please enter a todo item (max 120 chars).",
};

export type I18nKey = keyof typeof KO;

/** 현재 활성 표시 언어를 설정하고 <html lang>을 동기화한다. */
export function setresolvedlang(lang: string): ResolvedLang {
  currentlang = lang === "en" ? "en" : "ko";
  if (typeof document !== "undefined") {
    document.documentElement.lang = currentlang;
  }
  return currentlang;
}

/** 현재 활성 표시 언어 반환 */
export function getresolvedlang(): ResolvedLang {
  return currentlang;
}

/** 키에 해당하는 현재 언어 문자열 조회 및 {var} 치환 */
export function t(key: I18nKey, vars?: Record<string, string | number>): string {
  const dict = currentlang === "en" ? EN : KO;
  let text = dict[key] ?? KO[key];
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      text = text.split(`{${k}}`).join(String(v));
    }
  }
  return text;
}

/** HTML 내 data-i18n / data-i18n-html / data-i18n-title / data-i18n-aria 속성을 일괄 번역한다. */
export function applydomi18n(root: ParentNode = document): void {
  if (typeof document !== "undefined") {
    document.title = t("window_title");
  }
  root.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    const key = el.dataset.i18n as I18nKey | undefined;
    if (key && key in KO) el.textContent = t(key);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-html]").forEach((el) => {
    const key = el.dataset.i18nHtml as I18nKey | undefined;
    if (key && key in KO) el.innerHTML = t(key);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((el) => {
    const key = el.dataset.i18nTitle as I18nKey | undefined;
    if (key && key in KO) el.title = t(key);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-aria]").forEach((el) => {
    const key = el.dataset.i18nAria as I18nKey | undefined;
    if (key && key in KO) el.setAttribute("aria-label", t(key));
  });
}

/** 밀리초 값을 현재 언어 단위(초 / s) 문자열로 포맷 */
export function formatsec(ms: number): string {
  const sec = (ms / 1000).toFixed(1);
  return currentlang === "en" ? `${sec}s` : `${sec}초`;
}

/** 분 값을 현재 언어 단위(분 / min) 문자열로 포맷 */
export function formatmin(min: number): string {
  return currentlang === "en" ? `${min} min` : `${min}분`;
}

const CHAR_EN: Record<string, string> = {
  cat: "Cat",
  dog: "Dog",
  rabbit: "Rabbit",
  bear: "Bear",
  panda: "Panda",
  fox: "Fox",
  hamster: "Hamster",
  koala: "Koala",
  tiger: "Tiger",
  frog: "Frog",
  penguin: "Penguin",
  chick: "Chick",
  pig: "Pig",
  unicorn: "Unicorn",
  otter: "Otter",
};

/** 15종 순환 캐릭터 표시 이름(한/영) */
export function charlabel(id: string, fallbackko: string): string {
  return currentlang === "en" ? (CHAR_EN[id] ?? fallbackko) : fallbackko;
}
