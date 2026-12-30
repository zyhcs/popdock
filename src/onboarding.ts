import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./onboarding.css";

const HOTKEY_LABELS: Record<string, string> = {
  off: "（未开启）",
  "Ctrl+Alt+Q": "Ctrl + Alt + Q",
  "Ctrl+Alt+Space": "Ctrl + Alt + 空格",
  "Ctrl+Shift+Space": "Ctrl + Shift + 空格",
  "Alt+Q": "Alt + Q",
  "Alt+Shift+Q": "Alt + Shift + Q",
};

const hkEl = document.getElementById("hk") as HTMLElement;
const startBtn = document.getElementById("start") as HTMLButtonElement;
const settingsBtn = document.getElementById("open-settings") as HTMLButtonElement;

async function init() {
  // Take keyboard focus once the page is ready: when reopened from Settings,
  // Windows may leave the Settings window in front otherwise.
  try {
    await getCurrentWindow().setFocus();
  } catch {
    // ignore
  }
  try {
    const cfg = await invoke<{ hotkey?: string }>("get_config");
    const hk = (cfg.hotkey || "Ctrl+Alt+Space").trim();
    hkEl.textContent = HOTKEY_LABELS[hk] ?? (hk || "Ctrl + Alt + 空格");
  } catch {
    // keep the default label
  }
}

startBtn.addEventListener("click", () => {
  void invoke("complete_onboarding").catch(() => {});
});

settingsBtn.addEventListener("click", async () => {
  try {
    await invoke("complete_onboarding");
  } catch {
    // ignore
  }
  void invoke("show_settings").catch(() => {});
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    void invoke("complete_onboarding").catch(() => {});
  }
});

void init();
