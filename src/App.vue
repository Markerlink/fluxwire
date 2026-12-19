<script setup lang="ts">
import DarkSelect from "./components/DarkSelect.vue";

import { ref, computed, onMounted, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { LogicalSize } from "@tauri-apps/api/dpi";

interface Emote { code: string; url: string; }
interface ChatMessage {
  id: string; platform: string; channel: string;
  author: { display_name: string; color: string; badges: string[]; };
  text: string; emotes: Emote[];
}
interface StreamAlert { id: string; service: string; username: string; amount: string; currency: string; message: string; video_url?: string; audio_url?: string; duration_sec?: number; volume?: number; accent_color?: string; }
interface ChannelPointsItem { id: string; platform: string; channel: string; username: string; reward_title: string; cost: number; user_input: string; }
interface CustomAlertRule {
  id: string; name: string; trigger_type: string; match_value: string;
  title_template: string; message_template: string; accent_color: string; enabled: boolean;
  trigger_words?: string[]; video_url?: string; audio_url?: string; duration_sec?: number; volume?: number;
}
interface OverlayTheme {
  theme_id: string; font_family: string; font_size: number; bg_opacity: number;
  card_bg: string; text_color: string; accent_color: string; border_radius: number;
  hide_after_sec: number; show_platform: boolean; show_badges: boolean;
  emote_size: number; badge_scale: number;
}
interface StreamStatsPayload { platform: string; channel: string; viewers: number | null; likes: number | null; }
type FeedItem =
  | { kind: "chat"; data: ChatMessage }
  | { kind: "alert"; data: StreamAlert }
  | { kind: "points"; data: ChannelPointsItem };
interface Token { type: "text" | "emote"; value: string; alt?: string; }

// 20 оригинальных тем без проблем с авторскими правами
const PRESET_THEMES: Array<{ id: string; name: string; card_bg: string; text_color: string; accent_color: string; border_radius: number }> = [
  { id: "obsidian-slate", name: "01. Obsidian Slate", card_bg: "#0f1117", text_color: "#f1f5f9", accent_color: "#38bdf8", border_radius: 10 },
  { id: "neon-cyber", name: "02. Neon Grid", card_bg: "#090d16", text_color: "#e0f2fe", accent_color: "#22d3ee", border_radius: 4 },
  { id: "mint-terminal", name: "03. Mint Terminal", card_bg: "#071310", text_color: "#dcfce7", accent_color: "#10b981", border_radius: 6 },
  { id: "amber-sunset", name: "04. Amber Sunset", card_bg: "#17100a", text_color: "#ffedd5", accent_color: "#f59e0b", border_radius: 12 },
  { id: "crimson-noir", name: "05. Crimson Noir", card_bg: "#160a0e", text_color: "#ffe4e6", accent_color: "#f43f5e", border_radius: 8 },
  { id: "arctic-frost", name: "06. Arctic Frost", card_bg: "#0c1524", text_color: "#f0f9ff", accent_color: "#7dd3fc", border_radius: 14 },
  { id: "royal-amethyst", name: "07. Royal Amethyst", card_bg: "#130c1f", text_color: "#f3e8ff", accent_color: "#a855f7", border_radius: 10 },
  { id: "emerald-forest", name: "08. Emerald Forest", card_bg: "#091610", text_color: "#d1fae5", accent_color: "#34d399", border_radius: 10 },
  { id: "coral-reef", name: "09. Coral Reef", card_bg: "#180e12", text_color: "#fff1f2", accent_color: "#fb7185", border_radius: 14 },
  { id: "solar-flare", name: "10. Solar Flare", card_bg: "#181206", text_color: "#fef9c3", accent_color: "#eab308", border_radius: 8 },
  { id: "midnight-cobalt", name: "11. Midnight Cobalt", card_bg: "#091022", text_color: "#dbeafe", accent_color: "#3b82f6", border_radius: 10 },
  { id: "rose-quartz", name: "12. Rose Quartz", card_bg: "#1a0d16", text_color: "#fce7f3", accent_color: "#ec4899", border_radius: 16 },
  { id: "sandstone", name: "13. Sandstone", card_bg: "#171411", text_color: "#f5f5f4", accent_color: "#d6d3d1", border_radius: 6 },
  { id: "graphite-mono", name: "14. Graphite Mono", card_bg: "#111111", text_color: "#e5e5e5", accent_color: "#a3a3a3", border_radius: 2 },
  { id: "toxic-lime", name: "15. Toxic Lime", card_bg: "#0c1407", text_color: "#ecfccb", accent_color: "#84cc16", border_radius: 8 },
  { id: "lavender-mist", name: "16. Lavender Mist", card_bg: "#12101e", text_color: "#ede9fe", accent_color: "#8b5cf6", border_radius: 12 },
  { id: "steel-blue", name: "17. Steel Blue", card_bg: "#0e1621", text_color: "#e2e8f0", accent_color: "#64748b", border_radius: 6 },
  { id: "copper-forge", name: "18. Copper Forge", card_bg: "#180f0a", text_color: "#ffedd5", accent_color: "#ea580c", border_radius: 8 },
  { id: "cherry-blossom", name: "19. Cherry Blossom", card_bg: "#190c12", text_color: "#ffe4e6", accent_color: "#f472b6", border_radius: 14 },
  { id: "deep-void", name: "20. Deep Void", card_bg: "#050608", text_color: "#f8fafc", accent_color: "#06b6d4", border_radius: 10 },
];

const PLATFORM_OPTIONS = [
  { value: "twitch", label: "Twitch (+7TV & Баллы)" },
  { value: "youtube", label: "YouTube Live" },
  { value: "vkvideo", label: "VK Video Live" },
  { value: "kick", label: "Kick" },
  { value: "trovo", label: "Trovo" },
  { value: "goodgame", label: "GoodGame" },
  { value: "dlive", label: "DLive" },
  { value: "odysee", label: "Odysee" },
  { value: "bigolive", label: "Bigo Live" },
  { value: "nimotv", label: "Nimo TV" },
];

const ALERT_TRIGGER_OPTIONS = [
  { value: "command", label: "Команда в чате (напр. !аларм)" },
  { value: "points", label: "Награда за баллы (название / слова-триггеры)" },
  { value: "keyword", label: "Слово-триггер в чате" },
  { value: "any_chat", label: "Любое сообщение в чате" },
];

const PRESET_THEME_OPTIONS = computed(() =>
  PRESET_THEMES.map((p) => ({ value: p.id, label: p.name }))
);

const VOICE_SELECT_OPTIONS = computed(() =>
  VOICE_PRESETS.map((v) => ({ value: v.id, label: v.label }))
);

const isDetachedChat = new URLSearchParams(window.location.search).get("view") === "chat";
const activeTab = ref<"channels" | "style" | "donations" | "alerts" | "settings">("channels");
const styleTarget = ref<"chat" | "obs">("chat");

const feed = ref<FeedItem[]>([]);
const activeChannels = ref<string[]>([]);
const selectedPlatform = ref("twitch");
const channelInput = ref("");
const testInput = ref("Проверка чата, баллов и алертов!");
const statusLog = ref("FluxWire активен");
const chatBox = ref<HTMLElement | null>(null);
const statsMap = ref<Record<string, StreamStatsPayload>>({});

const perPlatformStats = computed(() => {
  const keys = new Set<string>([...activeChannels.value, ...Object.keys(statsMap.value)]);
  return Array.from(keys).map((key) => {
    const existing = statsMap.value[key];
    if (existing) return { key, ...existing };
    const [platform = "stream", channel = key] = key.split(":");
    return { key, platform, channel, viewers: null as number | null, likes: null as number | null };
  });
});

const fontOptions = [
  { label: "Inter / Без засечек", value: "'Inter', 'Segoe UI', sans-serif" },
  { label: "JetBrains Mono (Моно)", value: "'JetBrains Mono', 'Fira Code', monospace" },
  { label: "Roboto / Noto Sans", value: "'Noto Sans', 'Roboto', sans-serif" },
  { label: "Ubuntu / Системный", value: "system-ui, -apple-system, sans-serif" },
  { label: "Georgia (С засечками)", value: "'Georgia', serif" },
];

const obsTheme = ref<OverlayTheme>({
  theme_id: "obsidian-slate", font_family: "'Inter', 'Segoe UI', sans-serif",
  font_size: 16, bg_opacity: 0.88, card_bg: "#0f1117", text_color: "#f1f5f9",
  accent_color: "#38bdf8", border_radius: 10, hide_after_sec: 0,
  show_platform: true, show_badges: true, emote_size: 26, badge_scale: 1.0,
});

const chatTheme = ref<OverlayTheme>({
  theme_id: "obsidian-slate", font_family: "'Inter', 'Segoe UI', sans-serif",
  font_size: 13, bg_opacity: 0.94, card_bg: "#131620", text_color: "#e2e8f0",
  accent_color: "#38bdf8", border_radius: 8, hide_after_sec: 0,
  show_platform: true, show_badges: true, emote_size: 22, badge_scale: 0.95,
});

const activeEditedTheme = computed(() => styleTarget.value === "obs" ? obsTheme.value : chatTheme.value);

const windowOpacity = ref(1.0);
const autoOpenChat = ref(false);

const dynamicStyleVars = computed(() => {
  const t = chatTheme.value;
  return {
    "--chat-font-family": t.font_family,
    "--chat-font-size": `${t.font_size}px`,
    "--chat-bg-opacity": `${t.bg_opacity}`,
    "--chat-card-bg": t.card_bg,
    "--chat-text-color": t.text_color,
    "--chat-accent-color": t.accent_color,
    "--chat-radius": `${t.border_radius}px`,
    "--chat-emote-size": `${t.emote_size}px`,
    "--chat-badge-scale": `${t.badge_scale}`,
    "--win-opacity": `${windowOpacity.value}`,
    "--chat-win-bg-opacity": `${isChatWindow ? chatBgOpacity.value : 1}`,
    "--chat-msg-opacity": `${isChatWindow ? chatMsgOpacity.value : 1}`,
    "--chat-online-opacity": `${isChatWindow ? chatOnlineOpacity.value : 1}`,
  };
});

// Донаты (5 сервисов)
const donationsCfg = ref({
  da_token: "",
  donatty_token: "",
  streamelements_jwt: "",
  streamlabs_token: "",
  boosty_slug: "",
});

// Баллы канала и кастомные алерты
const pointsRewardTitle = ref("Озвучка в эфир");
const pointsCost = ref(250);
const pointsUserInput = ref("Поставь трек или скажи привет!");
const customAlerts = ref<CustomAlertRule[]>([]);
const newAlertName = ref("Кастомный алерт");
const newAlertTrigger = ref("command");
const newAlertMatch = ref("!аларм");
const newAlertTitle = ref("Алерт от {user}");
const newAlertMsg = ref("{user} активировал событие!");
const newAlertColor = ref("#f59e0b");
const newAlertTriggerWords = ref("");
const newAlertVideoUrl = ref("");
const newAlertAudioUrl = ref("");
const newAlertDuration = ref(6);
const newAlertVolume = ref(85);
const uploadingMedia = ref(false);
const editingAlertId = ref<string | null>(null);
const alertsListOpen = ref(true);

function isImageMediaUrl(url?: string): boolean {
  if (!url) return false;
  return /\.(gif|webp|png|jpe?g|avif|bmp)(\?|&|$)/i.test(url);
}

async function uploadAlertMedia(e: Event, kind: "video" | "audio") {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  uploadingMedia.value = true;
  statusLog.value = `Загрузка ${kind === "video" ? "видео" : "аудио"}: ${file.name}...`;
  try {
    const resp = await fetch(`http://127.0.0.1:9451/upload?name=${encodeURIComponent(file.name)}`, {
      method: "POST",
      headers: { "Content-Type": "application/octet-stream" },
      body: await file.arrayBuffer(),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    if (kind === "video") {
      newAlertVideoUrl.value = data.url;
    } else {
      newAlertAudioUrl.value = data.url;
    }
    statusLog.value = `✅ Загружено: ${file.name}`;
  } catch (err) {
    statusLog.value = `❌ Ошибка загрузки медиа: ${err}`;
  } finally {
    uploadingMedia.value = false;
    input.value = "";
  }
}

// Настройки
const stopWordsInput = ref("");
const ttsEnabled = ref(true);
const ttsDonationsOnly = ref(false);
const ttsVoice = ref("male_maxim");

const VOICE_PRESETS = [
  { id: "male_maxim", label: "👨 Максим (Мужской, стандарт)", gender: "male", rate: 1.0, pitch: 0.85 },
  { id: "male_artem", label: "🧔 Артём (Мужской, глубокий)", gender: "male", rate: 0.94, pitch: 0.68 },
  { id: "female_alisa", label: "👩 Алиса (Женский, чистый)", gender: "female", rate: 1.03, pitch: 1.18 },
  { id: "female_elena", label: "👱‍♀️ Елена (Женский, мягкий)", gender: "female", rate: 0.98, pitch: 1.32 },
];
const chatAlwaysOnTop = ref(true);
const chatWidth = ref(420);
const chatHeight = ref(620);
const chatCompact = ref(false);

const inputPlaceholder = computed(() => {
  switch (selectedPlatform.value) {
    case "twitch": return "Ник канала (напр. shroud)";
    case "youtube": return "@канал или ID видео (напр. jfKfPfyJRdk)";
    case "vkvideo": return "Ник на VK Video Live";
    case "kick": return "Ник или числовой chatroom_id";
    case "trovo": return "Ник канала на Trovo";
    case "goodgame": return "Ник канала на GoodGame";
    case "dlive": return "Ник стримера на DLive";
    case "odysee": return "@канал или ссылка на Odysee";
    case "bigolive": return "ID комнаты Bigo Live";
    case "nimotv": return "ID комнаты Nimo TV";
    default: return "Введите канал...";
  }
});

function tokenizeMessage(msg: ChatMessage): Token[] {
  const map = new Map<string, string>();
  for (const e of msg.emotes || []) map.set(e.code, e.url);
  return msg.text.split(/(\s+)/).map((part) => {
    const url = map.get(part);
    return url ? { type: "emote", value: url, alt: part } : { type: "text", value: part };
  });
}

function playDonationSound() {
  try {
    const AudioCtx = window.AudioContext || (window as any).webkitAudioContext;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(587.33, ctx.currentTime);
    osc.frequency.setValueAtTime(880, ctx.currentTime + 0.15);
    gain.gain.setValueAtTime(0.15, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.8);
    osc.connect(gain); gain.connect(ctx.destination);
    osc.start(); osc.stop(ctx.currentTime + 0.8);
  } catch (e) { console.error(e); }
}

async function speakText(text: string, force = false) {
  const clean = text.trim();
  if (!clean) return;
  if (!force && !ttsEnabled.value) return;
  try {
    const res = await invoke<string>("speak_tts", { text: clean, voice: ttsVoice.value });
    if (force) statusLog.value = res;
  } catch (e) {
    statusLog.value = `Ошибка TTS: ${e}`;
  }
}

function spawnChatWindow() {
  const chatWin = new WebviewWindow("chat-window", {
    title: "FluxWire — Окно чата",
    url: "/?view=chat",
    width: Number(chatWidth.value) || 420,
    height: Number(chatHeight.value) || 620,
    alwaysOnTop: chatAlwaysOnTop.value,
    transparent: true,
  });
  chatWin.once("tauri://error", (e) => { statusLog.value = `Ошибка окна чата: ${JSON.stringify(e)}`; });
}

async function openChatWindow() {
  try {
    const existing = await WebviewWindow.getByLabel("chat-window");
    if (existing) {
      await existing.show();
      await existing.setAlwaysOnTop(chatAlwaysOnTop.value);
      await existing.setSize(new LogicalSize(Number(chatWidth.value) || 420, Number(chatHeight.value) || 620));
      await existing.setFocus();
      return;
    }
  } catch {}
  spawnChatWindow();
}

async function hideChatWindow() {
  try {
    const existing = await WebviewWindow.getByLabel("chat-window");
    if (existing) await existing.hide();
  } catch {}
}

async function addChannel() {
  const ch = channelInput.value.trim();
  if (!ch) return;
  try {
    activeChannels.value = await invoke<string[]>("connect_channel", { platform: selectedPlatform.value, channel: ch });
    channelInput.value = "";
  } catch (err) { statusLog.value = `Ошибка: ${err}`; }
}

async function removeChannel(key: string) {
  try {
    activeChannels.value = await invoke<string[]>("disconnect_channel", { key });
    const nextStats = { ...statsMap.value };
    delete nextStats[key];
    statsMap.value = nextStats;
  } catch (err) { statusLog.value = `Ошибка: ${err}`; }
}

function selectPresetTheme(presetId: string) {
  const found = PRESET_THEMES.find((p) => p.id === presetId);
  if (!found) return;
  const target = activeEditedTheme.value;
  target.theme_id = found.id;
  target.card_bg = found.card_bg;
  target.text_color = found.text_color;
  target.accent_color = found.accent_color;
  target.border_radius = found.border_radius;
  applyEditedStyle();
}

async function applyEditedStyle() {
  const target = activeEditedTheme.value;
  const normalized: OverlayTheme = {
    theme_id: String(target.theme_id),
    font_family: String(target.font_family),
    font_size: Number(target.font_size),
    bg_opacity: Number(target.bg_opacity),
    card_bg: String(target.card_bg),
    text_color: String(target.text_color),
    accent_color: String(target.accent_color),
    border_radius: Number(target.border_radius),
    hide_after_sec: Number(target.hide_after_sec),
    show_platform: Boolean(target.show_platform),
    show_badges: Boolean(target.show_badges),
    emote_size: Number(target.emote_size),
    badge_scale: Number(target.badge_scale),
  };

  if (styleTarget.value === "obs") {
    obsTheme.value = normalized;
    await invoke("update_overlay_theme", { theme: normalized });
  } else {
    chatTheme.value = normalized;
    await invoke("update_chat_theme", { theme: normalized });
  }
}

async function saveDonations() {
  await invoke("save_donations_config", { don: donationsCfg.value });
  statusLog.value = "Настройки сервисов донатов сохранены";
}

async function testChannelPoints() {
  await invoke("send_test_channel_points", {
    rewardTitle: pointsRewardTitle.value,
    cost: Number(pointsCost.value) || 100,
    userInput: pointsUserInput.value,
  });
}

// === FLUX_ALERT_CRUD_START ===
function resetAlertForm() {
  editingAlertId.value = null;
  newAlertName.value = "Кастомный алерт";
  newAlertTrigger.value = "command";
  newAlertMatch.value = "!аларм";
  newAlertTriggerWords.value = "";
  newAlertTitle.value = "Алерт от {user}";
  newAlertMsg.value = "{user} активировал событие!";
  newAlertColor.value = "#f59e0b";
  newAlertVideoUrl.value = "";
  newAlertAudioUrl.value = "";
  newAlertDuration.value = 6;
  newAlertVolume.value = 85;
}

function startEditCustomAlert(rule: CustomAlertRule) {
  editingAlertId.value = rule.id;
  newAlertName.value = rule.name || "";
  newAlertTrigger.value = rule.trigger_type || "command";
  newAlertMatch.value = rule.match_value || "";
  newAlertTriggerWords.value = Array.isArray(rule.trigger_words) ? rule.trigger_words.join(", ") : "";
  newAlertTitle.value = rule.title_template || "";
  newAlertMsg.value = rule.message_template || "";
  newAlertColor.value = rule.accent_color || "#f59e0b";
  newAlertVideoUrl.value = rule.video_url || "";
  newAlertAudioUrl.value = rule.audio_url || "";
  newAlertDuration.value = Number(rule.duration_sec) || 6;
  const rawVol = typeof rule.volume === "number" ? rule.volume : 0.85;
  newAlertVolume.value = rawVol <= 1 ? Math.round(rawVol * 100) : Math.round(rawVol);
  statusLog.value = `✏️ Редактирование алерта: ${rule.name}`;
}

function cancelEditCustomAlert() {
  resetAlertForm();
  statusLog.value = "Редактирование алерта отменено";
}

async function addCustomAlertRule() {
  if (!newAlertName.value.trim()) {
    statusLog.value = "⚠ Введите название алерта";
    return;
  }
  const triggerWords = newAlertTriggerWords.value
    .split(",")
    .map((w) => w.trim())
    .filter(Boolean);

  const payload = {
    name: newAlertName.value.trim(),
    trigger_type: newAlertTrigger.value,
    match_value: newAlertMatch.value.trim(),
    trigger_words: triggerWords,
    title_template: newAlertTitle.value,
    message_template: newAlertMsg.value,
    accent_color: newAlertColor.value,
    video_url: newAlertVideoUrl.value.trim(),
    audio_url: newAlertAudioUrl.value.trim(),
    duration_sec: Math.max(1, Number(newAlertDuration.value) || 6),
    volume: Math.max(0, Math.min(1, (Number(newAlertVolume.value) || 85) / 100)),
  };

  if (editingAlertId.value) {
    const idx = customAlerts.value.findIndex((r) => r.id === editingAlertId.value);
    if (idx !== -1) {
      customAlerts.value[idx] = {
        ...customAlerts.value[idx],
        ...payload,
      };
      await invoke("save_custom_alerts", { alerts: customAlerts.value });
      statusLog.value = `✅ Алерт обновлён: ${payload.name}`;
      resetAlertForm();
      return;
    }
  }

  customAlerts.value.push({
    id: `${Date.now()}`,
    ...payload,
    enabled: true,
  });
  await invoke("save_custom_alerts", { alerts: customAlerts.value });
  resetAlertForm();
  statusLog.value = `✅ Алерт добавлен: ${payload.name}`;
}

async function toggleCustomAlertEnabled(id: string) {
  const rule = customAlerts.value.find((r) => r.id === id);
  if (!rule) return;
  rule.enabled = !rule.enabled;
  await invoke("save_custom_alerts", { alerts: customAlerts.value });
  statusLog.value = rule.enabled
    ? `✅ Алерт включён: ${rule.name}`
    : `⏸ Алерт отключён: ${rule.name}`;
}

async function removeCustomAlertRule(id: string) {
  const target = customAlerts.value.find((r) => r.id === id);
  customAlerts.value = customAlerts.value.filter((r) => r.id !== id);
  if (editingAlertId.value === id) {
    resetAlertForm();
  }
  await invoke("save_custom_alerts", { alerts: customAlerts.value });
  statusLog.value = target ? `🗑 Алерт удалён: ${target.name}` : "🗑 Алерт удалён";
}
// === FLUX_ALERT_CRUD_END ===

async function previewCustomAlert(rule: CustomAlertRule) {
  await invoke("trigger_custom_alert_preview", { rule });
}

async function saveAllSettings() {
  try {
    const words = stopWordsInput.value.split(",").map((s) => s.trim()).filter(Boolean);
    const w = Math.max(260, Number(chatWidth.value) || 420);
    const h = Math.max(300, Number(chatHeight.value) || 620);
    chatWidth.value = w;
    chatHeight.value = h;

    await invoke("save_settings", {
      payload: {
        stop_words: words,
        tts_enabled: Boolean(ttsEnabled.value),
        tts_donations_only: Boolean(ttsDonationsOnly.value),
        tts_voice: String(ttsVoice.value || "male_maxim"),
        chat_always_on_top: Boolean(chatAlwaysOnTop.value),
        chat_width: w,
        chat_height: h,
        chat_compact: Boolean(chatCompact.value),
        auto_open_chat: Boolean(autoOpenChat.value),
        window_opacity: Number(windowOpacity.value) || 1.0,
      },
    });

    try {
      const existing = await WebviewWindow.getByLabel("chat-window");
      if (existing) {
        await existing.setAlwaysOnTop(chatAlwaysOnTop.value);
        await existing.setSize(new LogicalSize(w, h));
      }
    } catch {}

    statusLog.value = "✅ Настройки сохранены и применены";
  } catch (e) {
    statusLog.value = `❌ Ошибка сохранения: ${e}`;
  }
}

async function triggerTestStats() { await invoke("send_test_stats"); }
async function triggerTestDonation() { await invoke("send_test_donation"); }
async function sendTest() { if (testInput.value.trim()) await invoke("send_test_message", { text: testInput.value }); }

async function scrollToBottom() {
  await nextTick();
  if (chatBox.value) chatBox.value.scrollTop = chatBox.value.scrollHeight;
}

onMounted(async () => {
  await listen<any>("flux-event", (event) => {
    const data = event.payload;
    if (data.event_type === "ChannelsUpdated") {
      activeChannels.value = data.payload;
    } else if (data.event_type === "Chat") {
      const msg: ChatMessage = data.payload;
      feed.value.push({ kind: "chat", data: msg });
      if (feed.value.length > 250) feed.value.shift();
      scrollToBottom();
      if (!isDetachedChat) {
        invoke("evaluate_alert_event", {
          eventKind: "chat",
          username: msg.author.display_name,
          platform: msg.platform,
          text: msg.text,
          rewardTitle: "",
        }).catch(() => {});
        if (ttsEnabled.value && !ttsDonationsOnly.value) {
          speakText(`${msg.author.display_name} пишет: ${msg.text}`);
        }
      }
    } else if (data.event_type === "ChannelPoints") {
      const cp: ChannelPointsItem = data.payload;
      feed.value.push({ kind: "points", data: cp });
      if (feed.value.length > 250) feed.value.shift();
      scrollToBottom();
      if (!isDetachedChat) {
        invoke("evaluate_alert_event", {
          eventKind: "points",
          username: cp.username,
          platform: cp.platform,
          text: cp.user_input || "",
          rewardTitle: cp.reward_title || "",
        }).catch(() => {});
        if (ttsEnabled.value) {
          speakText(`${cp.username} потратил ${cp.cost} баллов на ${cp.reward_title}. ${cp.user_input}`);
        }
      }
    } else if (data.event_type === "Alert") {
      const alert: StreamAlert = data.payload;
      feed.value.push({ kind: "alert", data: alert });
      if (feed.value.length > 250) feed.value.shift();
      scrollToBottom();
      if (!isDetachedChat) {
        if (alert.audio_url || (alert.video_url && !isImageMediaUrl(alert.video_url))) {
          invoke("play_alert_media", {
            audioUrl: alert.audio_url || "",
            videoUrl: alert.video_url || "",
            volume: typeof alert.volume === "number" ? alert.volume : 0.85,
          }).catch(() => playDonationSound());
        } else {
          playDonationSound();
        }
        if (ttsEnabled.value) {
          speakText(`${alert.username}. ${alert.message}`);
        }
      }
    } else if (data.event_type === "Stats") {
      const st: StreamStatsPayload = data.payload;
      const key = `${st.platform.toLowerCase()}:${st.channel.toLowerCase()}`;
      const prev = statsMap.value[key] || { platform: st.platform, channel: st.channel, viewers: null, likes: null };
      statsMap.value = {
        ...statsMap.value,
        [key]: {
          platform: st.platform, channel: st.channel,
          viewers: st.viewers !== null ? st.viewers : prev.viewers,
          likes: st.likes !== null ? st.likes : prev.likes,
        },
      };
    } else if (data.event_type === "Theme") {
      obsTheme.value = data.payload;
    } else if (data.event_type === "ChatTheme") {
      chatTheme.value = data.payload;
    } else if (data.event_type === "Settings") {
      ttsEnabled.value = data.payload.tts_enabled;
      ttsDonationsOnly.value = data.payload.tts_donations_only;
      if (data.payload.tts_voice) ttsVoice.value = data.payload.tts_voice;
      chatAlwaysOnTop.value = data.payload.chat_always_on_top;
      chatWidth.value = data.payload.chat_width;
      chatHeight.value = data.payload.chat_height;
      chatCompact.value = data.payload.chat_compact;
      autoOpenChat.value = data.payload.auto_open_chat;
      windowOpacity.value = data.payload.window_opacity;
    } else if (data.event_type === "Status") {
      statusLog.value = data.payload.info;
    }
  });

  const [channels, cachedStats] = await invoke<[string[], Record<string, StreamStatsPayload>]>("get_initial_state");
  activeChannels.value = channels;
  statsMap.value = cachedStats;

  const [loadedObs, loadedChat] = await invoke<[OverlayTheme, OverlayTheme]>("get_themes");
  obsTheme.value = loadedObs;
  chatTheme.value = loadedChat;

  donationsCfg.value = await invoke<typeof donationsCfg.value>("get_donations_config");
  customAlerts.value = await invoke<CustomAlertRule[]>("get_custom_alerts");

  const settings = await invoke<{
    stop_words: string[];
    tts_enabled: boolean;
    tts_donations_only: boolean;
    tts_voice: string;
    chat_always_on_top: boolean;
    chat_width: number;
    chat_height: number;
    chat_compact: boolean;
    auto_open_chat: boolean;
    window_opacity: number;
  }>("get_settings");

  stopWordsInput.value = (settings.stop_words || []).join(", ");
  ttsEnabled.value = Boolean(settings.tts_enabled);
  ttsDonationsOnly.value = Boolean(settings.tts_donations_only);
  ttsVoice.value = settings.tts_voice || "male_maxim";
  chatAlwaysOnTop.value = Boolean(settings.chat_always_on_top);
  chatWidth.value = Number(settings.chat_width) || 420;
  chatHeight.value = Number(settings.chat_height) || 620;
  chatCompact.value = Boolean(settings.chat_compact);
  autoOpenChat.value = Boolean(settings.auto_open_chat);
  windowOpacity.value = Number(settings.window_opacity) || 1.0;

  if (!isDetachedChat && autoOpenChat.value) {
    setTimeout(() => { openChatWindow(); }, 350);
  }
});

async function copyObsUrl(url: string, label: string) {
  try {
    await navigator.clipboard.writeText(url);
    statusLog.value = `📋 Скопировано (${label}): ${url}`;
  } catch {
    statusLog.value = `URL (${label}): ${url}`;
  }
}


function getChannelViewers(ch: any): number | null {
  if (!ch || typeof ch !== "object") return null;
  const raw =
    ch.viewers ??
    ch.viewerCount ??
    ch.viewer_count ??
    ch.concurrentViewers ??
    ch.concurrent_viewers ??
    ch.online ??
    ch.stats?.viewers ??
    ch.stats?.viewer_count ??
    null;
  if (raw === null || raw === undefined || raw === "") return null;
  const num = Number(raw);
  return Number.isFinite(num) ? num : null;
}

function formatViewerCount(ch: any): string {
  const n = getChannelViewers(ch);
  if (n === null) return "—";
  return new Intl.NumberFormat("ru-RU").format(n);
}

function shouldShowLikes(ch: any): boolean {
  const platform = String(ch?.platform ?? ch?.provider ?? ch?.service ?? "").toLowerCase();
  return platform !== "twitch";
}

import { getCurrentWebviewWindow as __fwGetWin } from "@tauri-apps/api/webviewWindow";
import { invoke as __fwInvoke } from "@tauri-apps/api/core";
import { listen as __fwListen, type UnlistenFn as __fwUnlisten } from "@tauri-apps/api/event";
import { ref as __fwRef, onMounted as __fwOnMounted, onUnmounted as __fwOnUnmounted, watch as __fwWatch } from "vue";

let __fwLabel = "main";
try { __fwLabel = __fwGetWin().label; } catch {}
const isChatWindow = __fwLabel === "chat-window";
const CHAT_LAYERS_KEY = "fluxwire.chat_layers.v1";
function loadChatLayers() {
  try {
    const raw = localStorage.getItem(CHAT_LAYERS_KEY);
    if (!raw) return { bg: 0.35, msg: 0.95, online: 1 };
    const p = JSON.parse(raw);
    const c = (v: unknown, d: number) => Math.min(1, Math.max(0, Number.isFinite(Number(v)) ? Number(v) : d));
    return { bg: c(p.bg, 0.35), msg: c(p.msg, 0.95), online: c(p.online, 1) };
  } catch { return { bg: 0.35, msg: 0.95, online: 1 }; }
}
const __initLayers = loadChatLayers();
const chatBgOpacity = __fwRef(__initLayers.bg);
const chatMsgOpacity = __fwRef(__initLayers.msg);
const chatOnlineOpacity = __fwRef(__initLayers.online);
__fwWatch([chatBgOpacity, chatMsgOpacity, chatOnlineOpacity], () => {
  saveChatLayers();
});
function saveChatLayers() {
  try {
    localStorage.setItem(CHAT_LAYERS_KEY, JSON.stringify({
      bg: chatBgOpacity.value,
      msg: chatMsgOpacity.value,
      online: chatOnlineOpacity.value,
    }));
  } catch {}
}

const chatTransparent = __fwRef(isChatWindow);
const clickThrough = __fwRef(false);
const clickThroughShortcut = __fwRef("Alt+Shift+C");
const clickThroughStatus = __fwRef("");
let __fwUnlistenFn: __fwUnlisten | null = null;

__fwWatch(chatTransparent, (val) => {
  document.documentElement.classList.toggle("fw-chat-transparent", isChatWindow && val);
}, { immediate: true });

async function setClickThroughMode(enabled: boolean) {
  if (!isChatWindow) return;
  try {
    clickThrough.value = await __fwInvoke<boolean>("set_chat_clickthrough", { enabled });
    clickThroughStatus.value = clickThrough.value ? "Click-through: ON" : "Click-through: OFF";
  } catch (e) {
    clickThroughStatus.value = String(e);
  }
}

async function applyClickThroughShortcut() {
  if (!isChatWindow) return;
  const shortcutStr = clickThroughShortcut.value.trim();
  if (!shortcutStr) return;
  try {
    await __fwInvoke("register_clickthrough_shortcut", { shortcutStr });
    clickThroughStatus.value = `Hotkey: ${shortcutStr}`;
  } catch (e) {
    clickThroughStatus.value = String(e);
  }
}

__fwOnMounted(async () => {
  if (!isChatWindow) return;
  try {
    clickThrough.value = await __fwInvoke<boolean>("get_chat_clickthrough");
    await applyClickThroughShortcut();
  } catch (e) {
    clickThroughStatus.value = String(e);
  }
  try {
    __fwUnlistenFn = await __fwListen<boolean>("clickthrough-changed", (ev) => {
      clickThrough.value = Boolean(ev.payload);
      clickThroughStatus.value = clickThrough.value ? "Click-through: ON" : "Click-through: OFF";
    });
  } catch {}
});

__fwOnUnmounted(() => {
  __fwUnlistenFn?.();
  __fwUnlistenFn = null;
  document.documentElement.classList.remove("fw-chat-transparent");
});

</script>

<template>
  <!-- ОТДЕЛЬНОЕ ОКНО ЧАТА -->
  <div
    v-if="isDetachedChat"
    class="detached-chat"
    :class="{ compact: chatCompact }"
    :style="dynamicStyleVars"
  >
    <header class="detached-header">
      <div class="platform-stats-list">
        <span v-if="perPlatformStats.length === 0" class="muted">Нет каналов</span>
        <div v-for="item in perPlatformStats" :key="item.key" class="platform-stat-chip">
          <span class="platform-tag" :class="item.platform">{{ item.platform }}</span>
          <span class="stat-channel">{{ item.channel }}</span>
          <span class="stat-val">👁 <b>{{ formatViewerCount(item) }}</b></span>
          <span v-if="shouldShowLikes(item)" class="stat-val">👍 <b>{{ item.likes !== null ? item.likes : "—" }}</b></span>
        </div>
      </div>
    </header>

    <section ref="chatBox" class="chat-feed custom-styled-feed">
      <div v-if="feed.length === 0" class="empty">Ожидание сообщений...</div>
      <template v-for="item in feed" :key="item.data.id">
        <div v-if="item.kind === 'chat'" class="msg-row custom-msg" :style="{ borderLeftColor: item.data.author.color }">
          <span v-if="chatTheme.show_platform" class="platform-tag custom-badge" :class="item.data.platform">{{ item.data.platform }}</span>
          <template v-if="chatTheme.show_badges">
            <span v-for="b in item.data.author.badges" :key="b" class="role-badge custom-badge">{{ b }}</span>
          
<div v-if="isChatWindow" class="fw-overlay-controls">
  <label class="fw-ctrl-item">
    <input type="checkbox" v-model="chatTransparent" />
    <span>Прозрачность</span>
  </label>
  <button type="button" class="fw-ctrl-btn" @click="setClickThroughMode(!clickThrough)">
    {{ clickThrough ? "Выкл. сквозные клики" : "Вкл. сквозные клики" }}
  </button>
  <input
    v-model="clickThroughShortcut"
    class="fw-ctrl-input"
    placeholder="Alt+Shift+C"
    @keydown.enter.prevent="applyClickThroughShortcut"
  />
  <button type="button" class="fw-ctrl-btn" @click="applyClickThroughShortcut">Хоткей</button>
  <span v-if="clickThroughStatus" class="fw-ctrl-status">{{ clickThroughStatus }}</span>
</div>

</template>
          <span class="author" :style="{ color: item.data.author.color }">{{ item.data.author.display_name }}:</span>
          <span class="text">
            <template v-for="(tok, idx) in tokenizeMessage(item.data)" :key="idx">
              <img v-if="tok.type === 'emote'" :src="tok.value" :alt="tok.alt" class="chat-emote custom-emote" />
              <span v-else>{{ tok.value }}</span>
            </template>
          </span>
        </div>
        <div v-else-if="item.kind === 'points'" class="points-row">
          ✨ <b>{{ item.data.username }}</b> — {{ item.data.reward_title }} ({{ item.data.cost }} бал.): {{ item.data.user_input }}
        </div>
        <div v-else class="alert-row">
          <div class="alert-top">
            <span class="alert-user">💰 {{ item.data.username }}</span>
            <span class="alert-sum">{{ item.data.amount }} {{ item.data.currency }}</span>
          </div>
          <div class="alert-text">{{ item.data.message }}</div>
          <img
            v-if="item.data.video_url && isImageMediaUrl(item.data.video_url)"
            :src="item.data.video_url"
            class="alert-video-preview"
            alt="alert media"
          />
          <video
            v-else-if="item.data.video_url"
            :src="item.data.video_url"
            autoplay
            muted
            playsinline
            class="alert-video-preview"
          />
          <div v-if="item.data.audio_url" class="alert-audio-tag">🎵 Воспроизведение аудио-алерта</div>
        </div>
      </template>
    </section>
  </div>

  <!-- ОСНОВНОЕ ОКНО УПРАВЛЕНИЯ -->
  <div v-else class="layout" :style="dynamicStyleVars">
    <aside class="sidebar">
      <div class="brand-row">
        <div class="brand">⚡ FluxWire</div>
        <button @click="openChatWindow" class="btn-window">🪟 Окно чата</button>
      </div>

      <div class="tabs">
        <button :class="{ active: activeTab === 'channels' }" @click="activeTab = 'channels'">Каналы</button>
        <button :class="{ active: activeTab === 'style' }" @click="activeTab = 'style'">Темы</button>
        <button :class="{ active: activeTab === 'donations' }" @click="activeTab = 'donations'">Донаты</button>
        <button :class="{ active: activeTab === 'alerts' }" @click="activeTab = 'alerts'">Алерты</button>
        <button :class="{ active: activeTab === 'settings' }" @click="activeTab = 'settings'">Настройки</button>
      </div>

      <!-- 1. Каналы -->
      <div v-if="activeTab === 'channels'" class="tab-panel">
        <div class="section-title">Подключить чат (10 платформ)</div>
        <div class="connect-form">
          <DarkSelect v-model="selectedPlatform" :options="PLATFORM_OPTIONS" />
          <input v-model="channelInput" @keyup.enter="addChannel" :placeholder="inputPlaceholder" />
          <button @click="addChannel" class="btn-primary">+ Подключить канал</button>
        </div>
        <div class="section-title">Потоки ({{ activeChannels.length }})</div>
        <div class="channel-list">
          <div v-if="activeChannels.length === 0" class="muted">Нет активных подключений</div>
          <div v-for="ch in activeChannels" :key="ch" class="channel-item">
            <span class="ch-name">{{ ch }}</span>
            <button @click="removeChannel(ch)" class="btn-remove">×</button>
          </div>
        </div>
      </div>

      <!-- 2. 20 тем и прозрачность -->
      <div v-if="activeTab === 'style'" class="tab-panel">
        <div class="section-title">Цель настройки</div>
        <div class="target-switch">
          <button :class="{ active: styleTarget === 'chat' }" @click="styleTarget = 'chat'">🪟 Окно чата</button>
          <button :class="{ active: styleTarget === 'obs' }" @click="styleTarget = 'obs'">🌐 Оверлей OBS</button>
        </div>

        <label class="control-row">
          <span>Одна из 20 тем (без АП):</span>
          <DarkSelect :model-value="activeEditedTheme.theme_id" :options="PRESET_THEME_OPTIONS" @change="selectPresetTheme" />
        </label>

        <label class="control-row">
          <span>Шрифт:</span>
          <DarkSelect v-model="activeEditedTheme.font_family" :options="fontOptions" @change="applyEditedStyle" />
        </label>

        <label class="control-row">
          <span>Размер шрифта: <b>{{ activeEditedTheme.font_size }}px</b></span>
          <input type="range" min="10" max="32" step="1" v-model.number="activeEditedTheme.font_size" @input="applyEditedStyle" />
        </label>

        <label class="control-row">
          <span>Прозрачность фона: <b>{{ Math.round(activeEditedTheme.bg_opacity * 100) }}%</b></span>
          <input type="range" min="0.05" max="1" step="0.05" v-model.number="activeEditedTheme.bg_opacity" @input="applyEditedStyle" />
        </label>

        <label class="control-row">
          <span>Скругление углов: <b>{{ activeEditedTheme.border_radius }}px</b></span>
          <input type="range" min="0" max="24" step="2" v-model.number="activeEditedTheme.border_radius" @input="applyEditedStyle" />
        </label>

        <label class="control-row">
          <span>Размер смайлов: <b>{{ activeEditedTheme.emote_size }}px</b></span>
          <input type="range" min="14" max="42" step="1" v-model.number="activeEditedTheme.emote_size" @input="applyEditedStyle" />
        </label>

        <label class="control-row">
          <span>Размер значков: <b>{{ Math.round(activeEditedTheme.badge_scale * 100) }}%</b></span>
          <input type="range" min="0.7" max="1.5" step="0.05" v-model.number="activeEditedTheme.badge_scale" @input="applyEditedStyle" />
        </label>

        <label class="checkbox-row"><input type="checkbox" v-model="activeEditedTheme.show_platform" @change="applyEditedStyle" /><span>Значок платформы</span></label>
        <label class="checkbox-row"><input type="checkbox" v-model="activeEditedTheme.show_badges" @change="applyEditedStyle" /><span>Значки ролей</span></label>
      </div>

      <!-- 3. Все сервисы донатов -->
      <div v-if="activeTab === 'donations'" class="tab-panel">
        <div class="section-title">Сервисы донатов и поддержки</div>
        <label class="control-row"><span>DonationAlerts (токен/ссылка):</span><input type="password" v-model="donationsCfg.da_token" placeholder="DA token..." /></label>
        <label class="control-row"><span>Donatty (токен):</span><input type="password" v-model="donationsCfg.donatty_token" placeholder="Donatty token..." /></label>
        <label class="control-row"><span>StreamElements (JWT):</span><input type="password" v-model="donationsCfg.streamelements_jwt" placeholder="SE JWT..." /></label>
        <label class="control-row"><span>Streamlabs (Socket token):</span><input type="password" v-model="donationsCfg.streamlabs_token" placeholder="Streamlabs token..." /></label>
        <label class="control-row"><span>Boosty (slug блога):</span><input type="text" v-model="donationsCfg.boosty_slug" placeholder="напр. my_blog" /></label>
        <button @click="saveDonations" class="btn-primary">Сохранить и подключить донаты</button>
        <button @click="triggerTestDonation" class="btn-gold">💰 Тест доната (500 RUB)</button>
      </div>

      <!-- 4. Баллы канала и свои алерты -->
      <div v-if="activeTab === 'alerts'" class="tab-panel alerts-tab-panel">
        <button
          type="button"
          class="section-toggle-btn"
          @click="alertsListOpen = !alertsListOpen"
        >
          <span>{{ alertsListOpen ? "▼" : "▶" }} Правила алертов ({{ customAlerts.length }})</span>
          <span class="toggle-hint">{{ alertsListOpen ? "Свернуть" : "Открыть" }}</span>
        </button>
        <div v-if="alertsListOpen" class="alerts-rules-wrap">
          <div v-if="customAlerts.length === 0" class="empty-rules-hint">
            Пока нет правил — создайте первый алерт ниже.
          </div>
          <div v-else class="channel-list alerts-rules-list">
          <div
            v-for="r in customAlerts"
            :key="r.id"
            class="channel-item alert-rule-item" @click="startEditCustomAlert(r)" title="Нажмите, чтобы редактировать правило"
            :class="{
              'alert-rule-editing': editingAlertId === r.id,
              'alert-rule-disabled': !r.enabled,
            }"
          >
            <div class="alert-rule-info">
              <div class="ch-name">
                <span class="rule-color-dot" :style="{ background: r.accent_color || '#f59e0b' }"></span>
                {{ r.name }}
                <span v-if="r.video_url" class="media-badge" title="Прикреплено видео / GIF">🎬</span>
                <span v-if="r.audio_url" class="media-badge" title="Прикреплено аудио">🎵</span>
              </div>
              <div class="alert-rule-sub">
                {{ r.match_value || r.trigger_type }}
                <span v-if="r.trigger_words && r.trigger_words.length" class="trigger-chip">
                  🏷 {{ r.trigger_words.join(", ") }}
                </span>
              </div>
            </div>
            <div class="alert-rule-actions">
              <button
                type="button" @click.stop="toggleCustomAlertEnabled(r.id)"
                class="btn-rule-act"
                :class="r.enabled ? 'btn-toggle-on' : 'btn-toggle-off'"
                :title="r.enabled ? 'Выключить алерт' : 'Включить алерт'"
              >
                {{ r.enabled ? "✓" : "○" }}
              </button>
              <button type="button" @click.stop="previewCustomAlert(r)" class="btn-rule-act" title="Тест алерта">▶</button>
              <button
                type="button" @click.stop="startEditCustomAlert(r)"
                class="btn-rule-act btn-edit"
                title="Редактировать алерт"
              >
                ✏️
              </button>
              <button
                type="button" @click.stop="removeCustomAlertRule(r.id)"
                class="btn-rule-act btn-del"
                title="Удалить алерт"
              >
                🗑
              </button>
            </div>
          </div>
        </div>

        </div>

        <div class="section-title" style="margin-top: 8px">
          {{ editingAlertId ? "✏️ Редактировать алерт" : "Создать свой алерт (видео / GIF / аудио / триггеры)" }}
        </div>
        <input v-model="newAlertName" placeholder="Название алерта (напр. Скример)" />
        <DarkSelect v-model="newAlertTrigger" :options="ALERT_TRIGGER_OPTIONS" />
        <input v-model="newAlertMatch" placeholder="Команда (!аларм) или название награды (можно пусто)" />
        <input v-model="newAlertTriggerWords" placeholder="Слова-триггеры через запятую (напр. бу, скример, трек)" />
        <input v-model="newAlertTitle" placeholder="Заголовок ({user}, {platform}, {reward})" />
        <input v-model="newAlertMsg" placeholder="Текст ({user}, {text}, {reward})" />

        <div class="media-pick-row">
          <input v-model="newAlertVideoUrl" placeholder="Видео / GIF URL или выберите файл (.mp4/.webm/.gif)" />
          <button
            v-if="newAlertVideoUrl"
            type="button"
            class="btn-clear-media"
            title="Убрать видео / GIF"
            @click="newAlertVideoUrl = ''"
          >
            ✕
          </button>
          <label class="btn-upload" title="Выбрать видео или GIF">
            🎬
            <input type="file" accept="video/*,image/gif,image/webp,image/png,image/jpeg" @change="(e) => uploadAlertMedia(e, 'video')" hidden />
          </label>
        </div>

        <div class="media-pick-row">
          <input v-model="newAlertAudioUrl" placeholder="Аудио URL или выберите файл (.mp3/.wav/.ogg)" />
          <button
            v-if="newAlertAudioUrl"
            type="button"
            class="btn-clear-media"
            title="Убрать аудио"
            @click="newAlertAudioUrl = ''"
          >
            ✕
          </button>
          <label class="btn-upload" title="Выбрать аудиофайл">
            🎵
            <input type="file" accept="audio/*" @change="(e) => uploadAlertMedia(e, 'audio')" hidden />
          </label>
        </div>

        <div class="alert-meta-grid">
          <label class="control-row">
            <span>Показ (сек)</span>
            <input type="number" min="1" max="60" v-model.number="newAlertDuration" />
          </label>
          <label class="control-row">
            <span>Громкость ({{ newAlertVolume }}%)</span>
            <input type="range" min="0" max="100" step="5" v-model.number="newAlertVolume" />
          </label>
          <label class="color-item" style="justify-content:center">
            <span>Цвет</span>
            <input type="color" v-model="newAlertColor" />
          </label>
        </div>

        <div class="edit-actions-row">
          <button @click="addCustomAlertRule" :disabled="uploadingMedia" class="btn-gold" style="flex:1">
            {{
              uploadingMedia
                ? "⏳ Загрузка файла..."
                : editingAlertId
                  ? "💾 Сохранить изменения"
                  : "+ Добавить свой алерт"
            }}
          </button>
          <button v-if="editingAlertId" type="button" @click="cancelEditCustomAlert" class="btn-cancel-edit">
            Отмена
          </button>
        </div>

        <div class="section-title" style="margin-top: 8px">Тест баллов канала</div>
        <input v-model="pointsRewardTitle" placeholder="Название награды" />
        <div class="size-grid">
          <input type="number" v-model.number="pointsCost" placeholder="Баллы" />
          <input v-model="pointsUserInput" placeholder="Текст зрителя (для проверки триггеров)" />
        </div>
        <button @click="testChannelPoints" class="btn-primary">✨ Тест награды за баллы</button>
      </div>

      <!-- 5. Настройки окон, прозрачности и фильтра -->
      <div v-if="activeTab === 'settings'" class="tab-panel">
        <div class="section-title">Окно чата и прозрачность</div>
        <label class="checkbox-row">
          <input type="checkbox" v-model="autoOpenChat" />
          <span>Открывать окно чата при запуске программы</span>
        </label>
        <label class="checkbox-row">
          <input type="checkbox" v-model="chatAlwaysOnTop" />
          <span>Окно чата поверх всех окон</span>
        </label>
        <label class="checkbox-row">
          <input type="checkbox" v-model="chatCompact" />
          <span>Компактные отступы в окне чата</span>
        </label>
        <label class="control-row">
          <span>Прозрачность интерфейса: <b>{{ Math.round(windowOpacity * 100) }}%</b></span>
          <input type="range" min="0.4" max="1" step="0.05" v-model.number="windowOpacity" />
        </label>
        <div class="size-grid">
          <label class="control-row"><span>Ширина (px)</span><input type="number" v-model.number="chatWidth" /></label>
          <label class="control-row"><span>Высота (px)</span><input type="number" v-model.number="chatHeight" /></label>
        </div>
        <div class="window-actions">
          <button @click="openChatWindow" class="btn-secondary-sm">Открыть чат</button>
          <button @click="hideChatWindow" class="btn-secondary-sm">Скрыть чат</button>
        </div>

        <div class="section-title" style="margin-top: 6px">Озвучка (TTS) и фильтр</div>
        <label class="checkbox-row"><input type="checkbox" v-model="ttsEnabled" /><span>Включить голос (TTS)</span></label>
        <label class="checkbox-row"><input type="checkbox" v-model="ttsDonationsOnly" /><span>Озвучивать только донаты</span></label>
        <label class="control-row">
          <span>Голос озвучки (2 мужских / 2 женских):</span>
          <DarkSelect v-model="ttsVoice" :options="VOICE_SELECT_OPTIONS" />
        </label>
        <button @click="speakText('Привет! Это проверка голосовой озвучки в FluxWire.', true)" class="btn-secondary-sm">
          🔊 Тест выбранного голоса
        </button>
        <textarea v-model="stopWordsInput" placeholder="Стоп-слова через запятую..." rows="2"></textarea>
        <button @click="saveAllSettings" class="btn-primary">Сохранить все настройки</button>
      </div>

      <div class="obs-card">
        <div class="obs-links-box">
          <div class="obs-row" @click="copyObsUrl('http://127.0.0.1:9450/chat', 'OBS Чат')" title="Нажмите, чтобы скопировать">
            <span class="obs-tag">💬 Чат:</span>
            <code>http://127.0.0.1:9450/chat</code>
          </div>
          <div class="obs-row" @click="copyObsUrl('http://127.0.0.1:9450/alerts', 'OBS Алерты')" title="Нажмите, чтобы скопировать">
            <span class="obs-tag">🔔 Алерты:</span>
            <code>http://127.0.0.1:9450/alerts</code>
          </div>
        </div>
        <div class="status-line">{{ statusLog }}</div>
      </div>
    </aside>

    <main class="main-area">
      <header class="feed-topbar">
        <div class="platform-stats-list">
          <span v-if="perPlatformStats.length === 0" class="muted">Подключите каналы для просмотра онлайна и лайков</span>
          <div v-for="item in perPlatformStats" :key="item.key" class="platform-stat-chip">
            <span class="platform-tag" :class="item.platform">{{ item.platform }}</span>
            <span class="stat-channel">{{ item.channel }}</span>
            <span class="stat-val">👁 <b>{{ formatViewerCount(item) }}</b></span>
            <span v-if="shouldShowLikes(item)" class="stat-val">👍 <b>{{ item.likes !== null ? item.likes : "—" }}</b></span>
          </div>
        </div>
        <button @click="triggerTestStats" class="btn-secondary-sm">Тест метрик</button>
      </header>

      <section ref="chatBox" class="chat-feed custom-styled-feed">
        <div v-if="feed.length === 0" class="empty">Лента готова. Подключите каналы, выберите тему или протестируйте алерты.</div>
        <template v-for="item in feed" :key="item.data.id">
          <div v-if="item.kind === 'chat'" class="msg-row custom-msg" :style="{ borderLeftColor: item.data.author.color }">
            <span v-if="chatTheme.show_platform" class="platform-tag custom-badge" :class="item.data.platform">{{ item.data.platform }}</span>
            <template v-if="chatTheme.show_badges">
              <span v-for="b in item.data.author.badges" :key="b" class="role-badge custom-badge">{{ b }}</span>
            </template>
            <span class="author" :style="{ color: item.data.author.color }">{{ item.data.author.display_name }}:</span>
            <span class="text">
              <template v-for="(tok, idx) in tokenizeMessage(item.data)" :key="idx">
                <img v-if="tok.type === 'emote'" :src="tok.value" :alt="tok.alt" class="chat-emote custom-emote" />
                <span v-else>{{ tok.value }}</span>
              </template>
            </span>
          </div>
          <div v-else-if="item.kind === 'points'" class="points-row">
            ✨ <b>{{ item.data.username }}</b> — {{ item.data.reward_title }} ({{ item.data.cost }} бал.): {{ item.data.user_input }}
          </div>
          <div v-else class="alert-row">
            <div class="alert-top">
              <span class="alert-user">💰 {{ item.data.username }}</span>
              <span class="alert-sum">{{ item.data.amount }} {{ item.data.currency }}</span>
              <span class="alert-service">{{ item.data.service }}</span>
            </div>
            <div class="alert-text">{{ item.data.message }}</div>
          <img
            v-if="item.data.video_url && isImageMediaUrl(item.data.video_url)"
            :src="item.data.video_url"
            class="alert-video-preview"
            alt="alert media"
          />
          <video
            v-else-if="item.data.video_url"
            :src="item.data.video_url"
            autoplay
            muted
            playsinline
            class="alert-video-preview"
          />
          <div v-if="item.data.audio_url" class="alert-audio-tag">🎵 Воспроизведение аудио-алерта</div>
          </div>
        </template>
      </section>

      <footer class="controls">
        <input v-model="testInput" @keyup.enter="sendTest" placeholder="Текст тестового сообщения..." />
        <button @click="sendTest">Тест чата</button>
        <button @click="triggerTestDonation" class="btn-gold-sm">💰 Тест доната</button>
      </footer>
    </main>
  </div>
</template>

<style>
* { box-sizing: border-box; margin: 0; padding: 0; }
body { background: #0b0d13; color: #e2e8f0; font-family: 'Inter', sans-serif; overflow: hidden; }
.layout { display: flex; height: 100vh; width: 100vw; opacity: var(--win-opacity, 1); }

.detached-chat { display: flex; flex-direction: column; height: 100vh; width: 100vw; background: rgba(11, 13, 19, var(--chat-win-bg-opacity, 0.35)); }
.detached-header { display: flex; align-items: center; padding: 7px 10px; background: rgba(19, 22, 32, var(--chat-online-opacity, 1)); opacity: var(--chat-online-opacity, 1); border-bottom: 1px solid #222736; }
.detached-chat.compact .chat-feed { padding: 8px; gap: 4px; }
.detached-chat.compact .msg-row { padding: 5px 8px; }

.platform-stats-list { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
.platform-stat-chip {
  display: inline-flex; align-items: center; gap: 6px;
  background: #1a1f2e; border: 1px solid #2a3146;
  padding: 4px 8px; border-radius: 6px; font-size: 0.78rem;
}
.stat-channel { color: #cbd5e1; font-weight: 600; max-width: 110px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.stat-val { color: #94a3b8; font-size: 0.75rem; }
.stat-val b { color: #f8fafc; }

.sidebar { width: 355px; background: #131620; border-right: 1px solid #222736; display: flex; flex-direction: column; padding: 12px; gap: 9px; }
.brand-row { display: flex; justify-content: space-between; align-items: center; }
.brand { font-weight: 800; font-size: 1.15rem; color: #38bdf8; }
.btn-window { background: #1e293b; color: #e2e8f0; border: 1px solid #334155; padding: 5px 9px; border-radius: 6px; font-size: 0.75rem; font-weight: 600; cursor: pointer; }
.btn-window:hover { background: #334155; }

.tabs { display: grid; grid-template-columns: repeat(5, 1fr); gap: 2px; background: #0b0d13; padding: 3px; border-radius: 8px; border: 1px solid #222736; }
.tabs button { background: transparent; color: #94a3b8; border: none; padding: 6px 2px; border-radius: 6px; font-size: 0.68rem; font-weight: 600; cursor: pointer; }
.tabs button.active { background: #1e293b; color: #38bdf8; }

.target-switch { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; background: #0b0d13; padding: 3px; border-radius: 7px; border: 1px solid #262b38; }
.target-switch button { background: transparent; color: #94a3b8; border: none; padding: 6px; border-radius: 5px; font-size: 0.76rem; font-weight: 600; cursor: pointer; }
.target-switch button.active { background: #0284c7; color: #fff; }

.tab-panel { flex: 1; display: flex; flex-direction: column; gap: 7px; overflow-y: auto; padding-right: 2px; }
.section-title { font-size: 0.7rem; text-transform: uppercase; color: #64748b; font-weight: 700; margin-top: 2px; }

.connect-form { display: flex; flex-direction: column; gap: 6px; }
select, input[type="text"], input[type="password"], input[type="number"], textarea, input:not([type]) {
  background: #0b0d13; border: 1px solid #262b38; color: #f8fafc;
  padding: 7px 9px; border-radius: 6px; outline: none; font-size: 0.82rem; resize: none; width: 100%;
}
.size-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.window-actions { display: flex; gap: 6px; }

.btn-primary { background: #0284c7; color: #fff; border: none; padding: 8px; border-radius: 6px; font-weight: 600; cursor: pointer; font-size: 0.82rem; }
.btn-primary:hover { background: #0369a1; }
.btn-gold { background: #d97706; color: #fff; border: none; padding: 8px; border-radius: 6px; font-weight: 700; cursor: pointer; font-size: 0.82rem; }
.btn-gold:hover { background: #b45309; }

.control-row { display: flex; flex-direction: column; gap: 3px; font-size: 0.78rem; color: #cbd5e1; }
.control-row b { color: #38bdf8; }
.checkbox-row { display: flex; align-items: center; gap: 7px; font-size: 0.78rem; color: #cbd5e1; cursor: pointer; }

.channel-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 5px; }
.muted { font-size: 0.8rem; color: #475569; }
.channel-item { display: flex; justify-content: space-between; align-items: center; background: #1c202e; padding: 6px 9px; border-radius: 6px; font-size: 0.8rem; }
.ch-name { font-weight: 600; color: #cbd5e1; word-break: break-all; }
.btn-remove { background: transparent; color: #ef4444; border: none; font-size: 1.1rem; cursor: pointer; line-height: 1; padding: 0 4px; }

.obs-card { background: #0b0d13; border: 1px solid #222736; padding: 8px 10px; border-radius: 8px; display: flex; flex-direction: column; gap: 3px; }
.obs-label { font-size: 0.7rem; color: #94a3b8; }
.obs-card code { font-size: 0.74rem; color: #38bdf8; word-break: break-all; }
.status-line { font-size: 0.72rem; color: #10b981; }

.main-area { flex: 1; display: flex; flex-direction: column; height: 100vh; }
.feed-topbar { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 8px 14px; background: #131620; border-bottom: 1px solid #222736; }
.btn-secondary-sm { background: #1e293b; color: #cbd5e1; border: 1px solid #334155; padding: 5px 9px; border-radius: 6px; font-size: 0.74rem; cursor: pointer; white-space: nowrap; }
.btn-secondary-sm:hover { background: #334155; }

.chat-feed { flex: 1; overflow-y: auto; padding: 14px; display: flex; flex-direction: column; gap: 7px; }
.custom-styled-feed {
  font-family: var(--chat-font-family, 'Inter', sans-serif);
  font-size: var(--chat-font-size, 13px);
  color: var(--chat-text-color, #e2e8f0);
}
.empty { color: #64748b; text-align: center; margin-top: 60px; font-size: 0.9rem; }

.msg-row {
  background: color-mix(in srgb, var(--chat-card-bg, #131620) calc(var(--chat-bg-opacity, 0.94) * 100%), transparent);
  opacity: var(--chat-msg-opacity, 1);
  padding: 8px 11px; border-radius: var(--chat-radius, 8px); border-left: 3px solid var(--chat-accent-color, #38bdf8);
  line-height: 1.45; word-break: break-word;
}
.points-row {
  background: rgba(20, 83, 45, 0.85); border-left: 4px solid #22c55e;
  padding: 9px 12px; border-radius: var(--chat-radius, 8px); color: #dcfce7;
}
.alert-row {
  background: linear-gradient(135deg, #451a03, #1e1b4b); border-left: 4px solid #f59e0b;
  padding: 10px 14px; border-radius: var(--chat-radius, 8px); color: #fef3c7;
}
.alert-top { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; }
.alert-user { font-weight: 800; color: #fbbf24; }
.alert-sum { background: #f59e0b; color: #090a0f; font-weight: 800; padding: 2px 7px; border-radius: 5px; font-size: 0.8em; }
.alert-service { font-size: 0.72rem; color: #fde68a; opacity: 0.75; margin-left: auto; }
.alert-text { line-height: 1.4; }

.platform-tag {
  font-size: calc(0.68em * var(--chat-badge-scale, 1));
  text-transform: uppercase; font-weight: 800; padding: 2px 5px; border-radius: 4px;
  margin-right: 4px; background: #334155; color: #fff; display: inline-block; vertical-align: middle;
}
.platform-tag.twitch { background: #9146ff; }
.platform-tag.youtube { background: #ef4444; }
.platform-tag.vkvideo { background: #0077ff; }
.platform-tag.kick { background: #53fc18; color: #090a0f; }
.platform-tag.trovo { background: #19d66b; color: #090a0f; }
.platform-tag.goodgame { background: #2563eb; }
.platform-tag.dlive { background: #ffd300; color: #090a0f; }
.platform-tag.odysee { background: #f97316; }

.role-badge {
  font-size: calc(0.65em * var(--chat-badge-scale, 1));
  background: #334155; color: #cbd5e1; padding: 1px 5px; border-radius: 4px;
  margin-right: 4px; font-weight: 700; display: inline-block; vertical-align: middle;
}
.author { font-weight: 700; margin-right: 6px; }
.chat-emote { height: var(--chat-emote-size, 22px); vertical-align: middle; margin: -4px 2px 0 2px; display: inline-block; }

.controls { display: flex; gap: 8px; padding: 12px 16px; background: #131620; border-top: 1px solid #222736; }
.controls input { flex: 1; }
.controls button { background: #334155; color: #fff; border: none; padding: 0 14px; border-radius: 6px; font-weight: 600; cursor: pointer; font-size: 0.85rem; }
.controls button:hover { background: #475569; }
.btn-gold-sm { background: #d97706 !important; }
.btn-gold-sm:hover { background: #b45309 !important; }

.media-pick-row { display: flex; gap: 5px; align-items: center; }
.media-pick-row input { flex: 1; }
.btn-upload {
  display: inline-flex; align-items: center; justify-content: center;
  background: #0d172a; border: 1px solid #253b63; color: #f0f6ff;
  width: 34px; height: 32px; border-radius: 6px; cursor: pointer; flex-shrink: 0; font-size: 0.95rem;
}
.btn-upload:hover { border-color: #38bdf8; background: #12213d; }
.alert-meta-grid { display: grid; grid-template-columns: 75px 1fr 56px; gap: 6px; align-items: center; }
.alert-rule-item { align-items: center; gap: 6px; }
.alert-rule-info { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.alert-rule-sub { font-size: 0.7rem; opacity: 0.75; word-break: break-word; }
.trigger-chip {
  display: inline-block; margin-left: 4px; background: #12213d; color: #7dd3fc;
  padding: 1px 5px; border-radius: 4px; font-size: 0.68rem;
}
.media-badge { margin-left: 4px; font-size: 0.8rem; }
.alert-video-preview {
  margin-top: 8px; max-width: 100%; max-height: 180px; border-radius: 8px;
  border: 1px solid rgba(251, 191, 36, 0.45); display: block;
}
.alert-audio-tag { margin-top: 4px; font-size: 0.74rem; color: #fde68a; opacity: 0.9; }

.obs-links-box { display: flex; flex-direction: column; gap: 4px; margin-bottom: 4px; }
.obs-row {
  display: flex; align-items: center; gap: 6px; cursor: pointer;
  padding: 3px 6px; border-radius: 5px; background: rgba(15, 23, 42, 0.7);
  border: 1px solid #1e293b; font-size: 0.72rem;
}
.obs-row:hover { border-color: #38bdf8; }
.obs-tag { color: #94a3b8; font-weight: 700; white-space: nowrap; }
.obs-row code { color: #38bdf8; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.alerts-tab-panel { overflow-y: auto; padding-right: 2px; }
.alerts-rules-list { max-height: 210px; overflow-y: auto; }
.empty-rules-hint { font-size: 0.76rem; color: #94a3b8; padding: 6px 2px; }
.rule-color-dot {
  display: inline-block; width: 8px; height: 8px; border-radius: 50%;
  margin-right: 5px; vertical-align: middle;
}
.alert-rule-editing {
  border-color: #38bdf8 !important;
  box-shadow: 0 0 0 1px rgba(56, 189, 248, 0.45);
  background: rgba(14, 165, 233, 0.12) !important;
}
.alert-rule-disabled { opacity: 0.52; }
.alert-rule-actions { display: flex; gap: 4px; flex-shrink: 0; }
.btn-rule-act {
  width: 26px; height: 26px; padding: 0; border-radius: 6px;
  border: 1px solid #253b63; background: #0d172a; color: #e2e8f0;
  cursor: pointer; font-size: 0.78rem;
  display: inline-flex; align-items: center; justify-content: center;
}
.btn-rule-act:hover { border-color: #38bdf8; background: #142544; }
.btn-toggle-on { color: #4ade80; border-color: rgba(74, 222, 128, 0.45); }
.btn-toggle-off { color: #94a3b8; }
.btn-edit:hover { border-color: #fbbf24; }
.btn-del:hover { border-color: #ef4444; background: rgba(239, 68, 68, 0.22); }
.btn-clear-media {
  width: 28px; height: 32px; border-radius: 6px; flex-shrink: 0;
  border: 1px solid #475569; background: #1e293b; color: #f87171;
  cursor: pointer; font-size: 0.8rem;
}
.btn-clear-media:hover { border-color: #ef4444; background: rgba(239, 68, 68, 0.2); }
.edit-actions-row { display: flex; gap: 6px; align-items: center; }
.btn-cancel-edit {
  padding: 8px 12px; border-radius: 7px; border: 1px solid #334155;
  background: #1e293b; color: #e2e8f0; cursor: pointer; font-size: 0.8rem; font-weight: 700;
}
.btn-cancel-edit:hover { border-color: #94a3b8; }

.alerts-tab-panel {
  display: flex;
  flex-direction: column;
  gap: 7px;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-right: 4px;
  position: relative;
  z-index: 2;
}
.alerts-tab-panel > * {
  flex-shrink: 0;
}
.section-toggle-btn {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  padding: 7px 10px;
  border-radius: 7px;
  border: 1px solid #253b63;
  background: #0d172a;
  color: #e2e8f0;
  font-size: 0.78rem;
  font-weight: 800;
  letter-spacing: 0.03em;
  text-transform: uppercase;
  cursor: pointer;
  flex-shrink: 0;
}
.section-toggle-btn:hover {
  border-color: #38bdf8;
  background: #132340;
}
.toggle-hint {
  font-size: 0.68rem;
  font-weight: 600;
  color: #7dd3fc;
  text-transform: none;
}
.alerts-rules-wrap {
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
}
.alerts-rules-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 220px;
  overflow-y: auto;
  flex-shrink: 0;
}
.alert-rule-item {
  cursor: pointer;
  pointer-events: auto;
  flex-shrink: 0;
}
.alert-rule-item:hover {
  border-color: #38bdf8;
}
</style>


<style>
html.fw-chat-transparent,
html.fw-chat-transparent body,
html.fw-chat-transparent #app {
  background: transparent;
}
.fw-overlay-controls {
  position: fixed;
  right: 10px;
  bottom: 10px;
  z-index: 9999;
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
  padding: 6px 8px;
  border-radius: 8px;
  background: rgba(15, 17, 24, 0.82);
  color: #e6e8f0;
  font-size: 12px;
}
.fw-ctrl-item { display: inline-flex; gap: 4px; align-items: center; }
.fw-ctrl-btn {
  padding: 3px 8px;
  border-radius: 6px;
  border: 1px solid rgba(255, 255, 255, 0.2);
  background: rgba(255, 255, 255, 0.1);
  color: inherit;
  cursor: pointer;
}
.fw-ctrl-input {
  width: 110px;
  padding: 3px 6px;
  border-radius: 6px;
  border: 1px solid rgba(255, 255, 255, 0.2);
  background: rgba(0, 0, 0, 0.35);
  color: inherit;
}
.fw-ctrl-status { opacity: 0.85; }
</style>
