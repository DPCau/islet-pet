import { translateDiagnostic } from "../lib/i18n";
import { useTranslation } from "../lib/useLocalization";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, nativeMacWindows } from "../lib/api";
import { DEFAULT_ISLAND_TIMING, displaySliderPatch, displayWidth, resetDisplayGeometry, type DisplaySlider } from "../lib/islandDisplay";
import { drawBuiltinPet } from "../lib/builtinPets";
import { HOST_IDS, HOST_LABEL, agentIcon } from "../lib/hostLabels";
import { DEFAULT_PET_FONTS, useSettings } from "../lib/useSettings";
import { AppearanceSettings } from "./AppearanceSettings";
import { UpdateSettings } from "./UpdateSettings";
import "../settings.css";
import { DeviceSettings } from "./DeviceSettings";
import type {
  HostDescriptor,
  Language,
  IslandDisplay,
  IslandDisplaySettings,
  IslandDismissMode,
  IslandMotion,
  Settings as Preferences,
  PetImage,
  PetPack,
  RuntimeInfo,
  SettingsPatch,
} from "../lib/types";
import {
  AlertIcon,
  ChatIcon,
  CheckIcon,
  CopyIcon,
  FolderIcon,
  InfoIcon,
  PawIcon,
  PlayIcon,
  RefreshIcon,
  IsletMark,
  IslandIcon,
  ShieldIcon,
  SlidersIcon,
  SparkleIcon,
  BluetoothIcon,
  WrenchIcon,
} from "../components/Icons";

type Tab = "general" | "island" | "pets" | "hosts" | "devices" | "preview" | "about";
type Toast = { kind: "ok" | "error"; text: string };

const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
function watchAppearance(notify: () => void) {
  systemDark.addEventListener("change", notify);
  return () => systemDark.removeEventListener("change", notify);
}

const STATUS_LABEL: Record<string, string> = {
  connected: "已收到事件",
  not_installed: "未接入",
  not_detected: "未检测到",
  needs_review: "待宿主确认",
  unsupported: "需插件",
  error: "需处理",
};

const SURFACE_LABEL: Record<string, string> = {
  cli: "CLI",
  desktop: "Desktop",
  ide: "IDE",
  app: "App",
};

const NAV: Array<{ id: Tab; label: string; icon: React.ReactNode }> = [
  { id: "general", label: "通用", icon: <SlidersIcon /> },
  { id: "island", label: "灵动岛", icon: <IslandIcon /> },
  { id: "pets", label: "桌宠", icon: <PawIcon /> },
  { id: "hosts", label: "接入", icon: <WrenchIcon /> },
  { id: "devices", label: "设备", icon: <BluetoothIcon /> },
  { id: "preview", label: "效果预览", icon: <SparkleIcon /> },
  { id: "about", label: "关于", icon: <InfoIcon /> },
];

function Toggle({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      className={`toggle ${checked ? "on" : ""}`}
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
    />
  );
}

function IslandDisplayControls({ settings, ready, onError }: {
  settings: Preferences;
  ready: boolean;
  onError: (error: unknown) => void;
}) {
  const { t } = useTranslation();
  const [screens, setScreens] = useState<IslandDisplay[]>([]);
  const [selected, setSelected] = useState("");
  const pending = useRef(Promise.resolve());
  const [drafts, setDrafts] = useState<Record<string, IslandDisplaySettings>>({});

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const receive = (screens: IslandDisplay[]) => {
      if (!disposed) setScreens(screens);
    };
    void (async () => {
      try {
        unlisten = await listen<IslandDisplay[]>("islet://displays", ({ payload }) => receive(payload));
        if (disposed) { unlisten(); return; }
        receive(await api.islandDisplays());
      } catch (error) {
        if (!disposed) onError(error);
      }
    })();
    return () => { disposed = true; unlisten?.(); };
  }, [onError]);

  const preferred = screens.find((screen) => screen.builtIn && screen.camera)
    ?? screens.find((screen) => screen.main) ?? screens[0];
  const display = screens.find((screen) => screen.id === selected) ?? preferred;
  if (!display) return null;
  const id = display.id;
  const prefs = drafts[id] ?? settings.islandDisplays?.[id] ?? {};
  const camera = display.camera;
  const width = displayWidth(prefs);
  const canPreview = ready && settings.islandEnabled && prefs.visible !== false;

  const save = (patch: IslandDisplaySettings, reset = false) => {
    const next = reset ? resetDisplayGeometry(prefs) : { ...prefs, ...patch };
    setDrafts((values) => ({ ...values, [id]: next }));
    pending.current = pending.current.then(async () => {
      try {
        await api.saveIslandDisplay(id, patch, reset);
      } catch (error) {
        onError(error);
      } finally {
        setDrafts((values) => {
          if (values[id] !== next) return values;
          const updated = { ...values };
          delete updated[id];
          return updated;
        });
      }
    });
  };

  const slider = (field: DisplaySlider, label: string, fallback: number, min: number, max: number, step = 1) => {
    const value = Math.round(prefs[field] ?? fallback);
    const unit = field.endsWith("Ms") ? t("毫秒") : t("点");
    return (
      <label className="row display-slider" key={field}>
        <span className="row-title row-main">{label}</span>
        <span className="display-value">{value} {unit}</span>
        <input type="range" value={value} min={min} max={max} step={step} aria-label={label}
          aria-valuetext={value + " " + unit} disabled={!ready}
          onChange={(event) => save(displaySliderPatch(prefs, field, Number(event.target.value)))} />
      </label>
    );
  };

  return (
    <div className="section island-display-settings">
      <div className="section-label">{t("显示器")}</div>
      <div className="panel">
        <div className="row">
          <label className="row-title" htmlFor="island-display">{t("显示器")}</label>
          <select id="island-display" value={id} onChange={(event) => setSelected(event.target.value)}>
            {screens.map((screen) => (
              <option key={screen.id} value={screen.id}>
                {screen.name} · {screen.frame.w} × {screen.frame.h}{screen.id === preferred?.id ? t(" · 优先") : ""}
              </option>
            ))}
          </select>
        </div>
        <div className="row">
          <div className="row-title">{t("在此屏显示")}</div>
          <Toggle label={t("在此屏显示")} checked={prefs.visible ?? true} onChange={(visible) => save({ visible })} />
        </div>
        <div className="row">
          <div className="row-main">
            <label className="row-title" htmlFor="island-expand-mode">{t("详情展开方式")}</label>
            <div className="row-desc">{t("悬停展开可先预览，点击详情后固定。")}</div>
          </div>
          <select id="island-expand-mode" value={prefs.expandMode ?? "hover"} disabled={!ready}
            onChange={(event) => save({ expandMode: event.target.value === "click" ? "click" : "hover" })}>
            <option value="hover">{t("悬停展开")}</option>
            <option value="click">{t("点击展开")}</option>
          </select>
        </div>
        <div className="row display-group">
          <div className="row-title">{camera ? t("刘海校准") : t("菜单栏胶囊")}</div>
          <button type="button" className="display-reset" disabled={!ready}
            onClick={() => save({}, true)}>{t("恢复自动尺寸")}</button>
        </div>
        {!camera && <div className="row">
          <div className="row-main">
            <div className="row-title">{t("自适应宽度")}</div>
            <div className="row-desc">{t("内容增多时向两侧等量展开，减少后等待再收缩。")}</div>
          </div>
          <Toggle label={t("自适应宽度")} checked={width.adaptive}
            onChange={(adaptiveWidth) => save({ adaptiveWidth })} />
        </div>}
        {!camera && width.adaptive ? <>
          {slider("minWidth", t("最小宽度"), width.min, 80, 480)}
          {slider("maxWidth", t("最大宽度"), width.max, 80, 480)}
          {slider("shrinkDelayMs", t("收缩等待"), DEFAULT_ISLAND_TIMING.shrinkDelayMs, 0, 3000, 50)}
        </> : slider("width", t("宽度"), camera?.w ?? 180, 80, 480)}
        {slider("height", t("高度"), camera?.h ?? Math.max(16, display.bar - 4), 16, 80)}
        {slider("offset", t("水平中心偏移"), 0, -160, 160)}
        {slider("radius", t("圆角半径"), camera ? 12 : (prefs.height ?? Math.max(16, display.bar - 4)) / 2, 0, 32)}
        {camera && <>
          <div className="row display-group"><div className="row-title">{t("状态伸出尺寸")}</div></div>
          {slider("wing", t("左右各伸出"), 56, 0, 144)}
          {slider("down", t("向下伸出"), 4, 0, 48)}
        </>}
        <div className="row display-group">
          <div className="row-title">{t("菜单栏让位")}</div>
          <button type="button" className="display-reset" disabled={!ready}
            onClick={() => save(DEFAULT_ISLAND_TIMING)}>{t("恢复本屏默认计时")}</button>
        </div>
        {slider("menuEnterDelayMs", t("靠近后等待"), DEFAULT_ISLAND_TIMING.menuEnterDelayMs, 0, 1000, 50)}
        {slider("menuExitDelayMs", t("离开后等待"), DEFAULT_ISLAND_TIMING.menuExitDelayMs, 0, 2000, 50)}
        {slider("menuMoveMs", t("移动时长"), DEFAULT_ISLAND_TIMING.menuMoveMs, 0, 1000, 20)}
        {!camera && slider("menuGap", t("让位后距菜单栏"), 6, 0, 32)}
        <div className="row display-actions">
          <div className="row-desc">{t("时长越短，移动越快。设为 0 时立即完成。减弱动画时最长为 140 毫秒，关闭动画时直接就位。")}</div>
          <div className="row-actions">
            <button type="button" className="ghost-btn" disabled={!canPreview}
              onClick={() => void pending.current.then(() => api.previewIslandMenu(id)).catch(onError)}>
              <PlayIcon />{t("预览让位")}
            </button>
            <button type="button" className="ghost-btn primary" disabled={!canPreview}
              onClick={() => void api.showIsland(id).catch(onError)}>{t("在此屏打开详情")}</button>
          </div>
        </div>
      </div>
    </div>
  );
}

function BuiltinThumb({ id }: { id: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = ref.current?.getContext("2d");
    if (!ctx) return;
    ctx.save();
    ctx.clearRect(0, 0, 160, 172);
    ctx.scale(160 / 240, 172 / 260);
    drawBuiltinPet(id, ctx, 240, 260, 0, "idle", true);
    ctx.restore();
  }, [id]);
  return <canvas ref={ref} width={160} height={172} />;
}

function SpriteThumb({ image }: { image: PetImage }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = 80 * dpr;
    canvas.height = 86 * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const img = new Image();
    img.onload = () => {
      const { sheet } = image;
      const scale = Math.min(76 / sheet.cellWidth, 82 / sheet.cellHeight);
      const dw = sheet.cellWidth * scale;
      const dh = sheet.cellHeight * scale;
      ctx.clearRect(0, 0, 80, 86);
      ctx.drawImage(
        img,
        0,
        0,
        sheet.cellWidth,
        sheet.cellHeight,
        (80 - dw) / 2,
        (86 - dh) / 2,
        dw,
        dh,
      );
    };
    img.src = image.dataUrl;
  }, [image]);
  return <canvas ref={ref} />;
}

export function Settings() {
  const { t, locale } = useTranslation();
  const { settings, ready, save } = useSettings();
  const dark = useSyncExternalStore(watchAppearance, () => systemDark.matches);
  const appearance = settings.appearance ?? "auto";
  const theme = appearance === "auto" ? (dark ? "dark" : "light") : appearance;
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [tab, setTab] = useState<Tab>("general");
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [hosts, setHosts] = useState<HostDescriptor[]>([]);
  const [hostsLoading, setHostsLoading] = useState(false);
  const [busyHost, setBusyHost] = useState<string | null>(null);
  const [pets, setPets] = useState<PetPack[]>([]);
  const [petImages, setPetImages] = useState<Record<string, PetImage>>({});
  const [hookCommand, setHookCommand] = useState("");
  const [checkingCodex, setCheckingCodex] = useState(false);
  const [codexCheck, setCodexCheck] = useState("");
  const checkCodex = async () => {
    setCheckingCodex(true);
    setCodexCheck("");
    try { setCodexCheck(await api.checkCodexCli()); }
    catch (error) { setCodexCheck(String(error)); }
    finally { setCheckingCodex(false); }
  };
  const [hookError, setHookError] = useState("");
  const [toast, setToast] = useState<Toast | null>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const showToast = useCallback((kind: Toast["kind"], text: string) => {
    setToast({ kind, text });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3600);
  }, []);

  const islandError = useCallback((error: unknown) => showToast("error", String(error)), [showToast]);
  const native = nativeMacWindows();
  const main = useRef<HTMLElement>(null);
  useEffect(() => { main.current?.scrollTo(0, 0); }, [tab]);

  const copy = useCallback(
    async (text: string) => {
      try {
        await navigator.clipboard.writeText(text);
        showToast("ok", t("已复制到剪贴板"));
      } catch {
        showToast("error", t("复制失败，请手动选择文本"));
      }
    },
    [showToast, t],
  );

  const refreshHosts = useCallback(async () => {
    setHostsLoading(true);
    try {
      const [list, command] = await Promise.all([api.hosts(), api.hookCommand().catch((error) => {
        setHookError(String(error));
        return "";
      })]);
      setHosts(list);
      setHookCommand(command);
      if (command) setHookError("");
    } catch (error) {
      showToast("error", t("检测宿主失败：{0}", translateDiagnostic(t, String(error))));
    } finally {
      setHostsLoading(false);
    }
  }, [showToast, t]);

  useEffect(() => {
    api.runtime().then(setRuntime).catch(() => undefined);

    api
      .pets()
      .then(async (list) => {
        setPets(list);
        const images: Record<string, PetImage> = {};
        for (const pack of list) {
          if (pack.source !== "pack") continue;
          try {
            images[pack.id] = await api.petImage(pack.id);
          } catch {
            // A broken pack falls back to Nori in the pet window.
          }
        }
        setPetImages(images);
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    if (tab === "hosts") void refreshHosts();
  }, [tab, refreshHosts]);

  const update = async (patch: SettingsPatch, okText?: string) => {
    try {
      await save(patch);
      if (okText) showToast("ok", okText);
    } catch (error) {
      showToast("error", t("保存失败：{0}", translateDiagnostic(t, String(error))));
    }
  };

  const toggleHost = async (host: HostDescriptor, enabled: boolean, interactive = false) => {
    setBusyHost(host.id);
    try {
      const updated = await api.setHost(host.id, enabled, interactive);
      setHosts((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      if (enabled) {
        showToast("ok", t("已更新 {0} 配置。请到宿主确认并重载。", host.name));
      } else {
        showToast("ok", t("已移除 {0} 的 islet-pet 条目。", host.name));
      }
    } catch (error) {
      showToast("error", translateDiagnostic(t, String(error)));
    } finally {
      setBusyHost(null);
    }
  };

  const demo = async (kind: string) => {
    try {
      await api.demo(kind);
    } catch (error) {
      showToast("error", translateDiagnostic(t, String(error)));
    }
  };

  const baseUrl = runtime ? runtime.ingressUrl : "http://127.0.0.1:47321";
  const curlExample = runtime
    ? `curl -sS -X POST '${baseUrl}/v1/events' \\\n  -H 'Authorization: Bearer ${runtime.token}' \\\n  -H 'Content-Type: application/json' \\\n  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"任务完成"}}'`
    : "";

  return (
    <div className="settings-root" data-appearance={theme}>
      <aside className="settings-sidebar">
        <div className="brand">
          <IsletMark />
          <div className="brand-name">Islet Pet</div>
        </div>
        <nav className="nav" aria-label={t("设置导航")}>
          {NAV.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`nav-item ${tab === item.id ? "active" : ""}`}
              aria-current={tab === item.id ? "page" : undefined}
              disabled={installing && item.id !== "about"}
              onClick={() => setTab(item.id)}
            >
              {item.icon}
              <span>{t(item.label)}</span>
              {item.id === "about" && updateAvailable && <span className="update-badge">{t("新版")}</span>}
            </button>
          ))}
        </nav>
        <div className="sidebar-foot">
          <ShieldIcon /> {t("本地存储")}{runtime && <span>v{runtime.version}</span>}
        </div>
      </aside>

      <main className="settings-main" ref={main}>
        {tab === "general" && (
          <>
            <div className="page-head"><div className="page-title">{t("通用")}</div></div>
            <div className="section">
              <div className="section-label">{t("语言")}</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <label className="row-title" htmlFor="app-language">{t("应用语言")}</label>
                    <div className="row-desc">{t("立即应用于所有应用窗口。默认跟随系统语言。")}</div>
                  </div>
                  <select id="app-language" value={settings.language} disabled={!ready}
                    onChange={(event) => void update({ language: event.target.value as Language })}>
                    <option value="system">{t("跟随系统")}</option>
                    <option value="en" lang="en">English</option>
                    <option value="zh-CN" lang="zh-CN">简体中文</option>
                    <option value="zh-TW" lang="zh-TW">繁體中文</option>
                    <option value="ja" lang="ja">日本語</option>
                  </select>
                </div>
              </div>
            </div>
            <AppearanceSettings value={appearance} disabled={!ready}
              onChange={(appearance) => void update({ appearance })} />

            <div className="section">
              <div className="section-label">{t("应用入口")}</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("在 Dock 中显示图标")}</div>
                    <div className="row-desc">{t("关闭后应用仍在运行，可从灵动岛、桌宠或菜单栏图标打开设置。")}</div>
                  </div>
                  <Toggle label={t("在 Dock 中显示图标")} checked={settings.dockVisible ?? true}
                    onChange={(dockVisible) => void update({ dockVisible })} />
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("在菜单栏显示图标")}</div>
                    <div className="row-desc">{t("点击菜单栏图标可快速打开设置。只在你开启时占用菜单栏位置。")}</div>
                  </div>
                  <Toggle label={t("在菜单栏显示图标")} checked={settings.menuBarIcon ?? false}
                    onChange={(menuBarIcon) => void update({ menuBarIcon })} />
                </div>
              </div>
            </div>
          </>
        )}

        {/* Keep the display selector and its queued edits alive when switching tabs. */}
        <div hidden={tab !== "island"}>
          <div className="page-head"><div className="page-title">{t("灵动岛")}</div></div>
          <div className="section">
            <div className="section-label">{t("显示与交互")}</div>
            <div className="panel">
              <div className="row">
                <div className="row-main">
                  <div className="row-title">{t("显示灵动岛")}</div>
                  <div className="row-desc">{t("在屏幕顶部显示任务进度、提问与审批。")}</div>
                </div>
                <Toggle
                  checked={settings.islandEnabled}
                  onChange={(value) => void update({ islandEnabled: value })}
                  label={t("显示灵动岛")}
                />
              </div>
              {native && <div className="row">
                <div className="row-main">
                  <div className="row-title">{t("空闲时隐藏灵动岛")}</div>
                  <div className="row-desc">{t("收到新任务或提醒时自动出现。")}</div>
                </div>
                <Toggle checked={settings.islandIdleHidden ?? false} label={t("空闲时隐藏灵动岛")}
                  onChange={(value) => void update({ islandIdleHidden: value })} />
              </div>}
              {native && <div className="row island-display-settings">
                <div className="row-main">
                  <label className="row-title" htmlFor="island-dismiss-mode">{t("详情收起方式")}</label>
                  <div className="row-desc">{t("固定展开后生效；悬停预览时移开鼠标仍会自动收起。")}</div>
                </div>
                <select id="island-dismiss-mode" value={settings.islandDismissMode} disabled={!ready}
                  onChange={(event) => void update({ islandDismissMode: event.target.value as IslandDismissMode })}>
                  <option value="outsideClick">{t("点击其他区域")}</option>
                  <option value="button">{t("点击收起按钮")}</option>
                </select>
              </div>}
            </div>
          </div>

          <div className="section island-display-settings">
            <div className="section-label">{t("状态展示")}</div>
            <div className="panel">
              <div className="row">
                <div className="row-main row-title">{t("显示 Agent 图标")}</div>
                <Toggle label={t("显示 Agent 图标")} checked={settings.islandShowAgentIcons}
                  onChange={(islandShowAgentIcons) => void update({ islandShowAgentIcons })} />
              </div>
              <div className="row">
                <fieldset className="island-icon-platforms" disabled={!ready || !settings.islandShowAgentIcons}>
                  <legend className="row-title">{t("显示平台")}</legend>
                  {HOST_IDS.map((host) => (
                    <label key={host}>
                      <input type="checkbox" checked={settings.islandIconHosts.includes(host)}
                        onChange={(event) => {
                          const hosts = settings.islandIconHosts;
                          const islandIconHosts = event.target.checked ? [...hosts, host] : hosts.filter((item) => item !== host);
                          void update({ islandIconHosts });
                        }} />
                      {host === "generic" ? t("通用 Agent") : HOST_LABEL[host]}
                    </label>
                  ))}
                </fieldset>
              </div>
              <label className="row">
                <span className="row-main">
                  <span className="row-title">{t("状态轮换间隔")}</span>
                  <span className="row-desc">{settings.islandRotationSeconds} {t("秒")}</span>
                </span>
                <input type="range" min={2} max={30} step={1} disabled={!ready}
                  value={settings.islandRotationSeconds}
                  onChange={(event) => void update({ islandRotationSeconds: Number(event.target.value) })} />
              </label>
            </div>
          </div>

          {native && <div className="section">
            <div className="section-label">{t("动画效果")}</div>
            <div className="panel island-display-settings">
              <div className="row">
                <label className="row-main row-title" htmlFor="island-motion">{t("动画效果")}</label>
                <select id="island-motion" value={settings.islandMotion} disabled={!ready}
                  onChange={(event) => void update({ islandMotion: event.target.value as IslandMotion })}>
                  <option value="spring">{t("轻弹")}</option>
                  <option value="reduced">{t("减弱")}</option>
                  <option value="off">{t("关闭")}</option>
                </select>
              </div>
              <div className="row">
                <div className="row-main row-title">{t("跟随系统减弱动态效果")}</div>
                <Toggle label={t("跟随系统减弱动态效果")} checked={settings.islandFollowSystemMotion}
                  onChange={(value) => void update({ islandFollowSystemMotion: value })} />
              </div>
              <div className="row">
                <div className="row-main row-title">{t("低电量模式下关闭动画")}</div>
                <Toggle label={t("低电量模式下关闭动画")} checked={settings.islandDisableMotionOnLowPower}
                  onChange={(value) => void update({ islandDisableMotionOnLowPower: value })} />
              </div>
            </div>
          </div>}

          {!native && <div className="section">
            <div className="section-label">{t("大小与位置")}</div>
            <div className="panel">
              <div className="row">
                <div className="row-main">
                  <div className="row-title">{t("灵动岛距顶部")}</div>
                  <div className="row-desc">{t("当前设置{0} px", Math.round(settings.islandTopOffset))}</div>
                </div>
                <input
                  type="range"
                  min={0}
                  max={120}
                  step={2}
                  value={settings.islandTopOffset}
                  onChange={(event) => void update({ islandTopOffset: Number(event.target.value) })}
                  aria-label={t("灵动岛距顶部")}
                />
              </div>
            </div>
          </div>}

          {native && <IslandDisplayControls settings={settings} ready={ready} onError={islandError} />}
        </div>

        {tab === "preview" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">{t("效果预览")}</div>
                <div className="page-sub">{t("无需接入 AI 宿主，即可体验灵动岛和桌宠的不同状态。")}</div>
              </div>
            </div>
            <div className="section">
              <div className="section-label">{t("任务状态演示")}</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("模拟任务进度与交互")}</div>
                    <div className="row-desc">{t("点击下方任一按钮，观察屏幕顶部的灵动岛和桌宠。展开灵动岛可查看详情、回答提问或处理模拟授权。")}</div>
                  </div>
                </div>
                <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-start", gap: 7 }}>
                  <button type="button" className="btn primary" onClick={() => void demo("prompt")}>
                    <PlayIcon /> {t("开始一个任务")}</button>
                  <button type="button" className="btn" onClick={() => void demo("progress")}>
                    {t("推进到 64%")}</button>
                  <button type="button" className="btn" onClick={() => void demo("question")}>
                    <ChatIcon /> {t("向你提问")}</button>
                  <button type="button" className="btn" onClick={() => void demo("permission")}>
                    <ShieldIcon /> {t("请求授权")}</button>
                  <button type="button" className="btn" onClick={() => void demo("complete")}>
                    <CheckIcon /> {t("完成")}</button>
                  <button type="button" className="btn" onClick={() => void demo("fail")}>
                    <AlertIcon /> {t("失败")}</button>
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("重置演示")}</div>
                    <div className="row-desc">{t("只清理本地模拟的 Codex CLI 会话，不会清除真实任务或待处理请求。")}</div>
                  </div>
                  <button type="button" className="btn" onClick={() => void demo("reset")}>
                    <RefreshIcon /> {t("重置演示")}</button>
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "hosts" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">{t("接入")}</div>
                <div className="page-sub">
                  {t("接入 AI 宿主或通用 HTTP / CLI。勾选宿主开启提醒，再按需开启逐次交互。改动前自动备份已有配置。")}</div>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void refreshHosts()}
                  disabled={hostsLoading || busyHost !== null}
                >
                  <RefreshIcon /> {hostsLoading ? t("检测中…") : t("重新检测")}
                </button>
              </div>
            </div>

            <div className="section">
              <div className="notice">
                <ShieldIcon />
                <div>
                  <strong>{hostsLoading ? t("正在检查本地入口…") : hosts[0]?.probeOk ? t("Hook 已通过本地鉴权") : t("本地 Hook 待检查")}</strong>
                  <div>{(hookError && translateDiagnostic(t, hookError)) || (hosts[0]?.probeOk
                    ? t("在宿主中确认并重载 Hook，发起一次会话后重新检测，即可核对事件是否到达。")
                    : t("请检查 islet-hook 的执行权限和应用运行状态。"))}</div>
                </div>
              </div>
            </div>

            <div className="section">
              <div className="section-label">{t("宿主 · {0}", hosts.length)}</div>
              <div className="panel">
                {hosts.length === 0 ? (
                  <div className="row">
                    <div className="row-desc" style={{ marginTop: 0 }}>
                      {hostsLoading ? t("正在检测…") : t("没有检测到任何宿主。应用仍然可以独立运行。")}
                    </div>
                  </div>
                ) : (
                  hosts.map((host) => {
                    const check = host.preflight;
                    const plugin = host.id === "dsh";
                    const busy = hostsLoading || busyHost !== null;
                    const canWrite = host.detected && !plugin && check.valid && check.writable;
                    const disabled = busy || !canWrite || (!host.installed && (!hookCommand || !host.probeOk || check.disabled !== false));
                    const canInteract = host.probeOk && check.disabled === false && check.current;
                    const mode = host.capabilities.toolGate ? t("每次调用工具前确认")
                      : host.capabilities.answer ? t("逐次审批与作答") : t("逐次审批");
                    return (
                      <div
                        key={host.id}
                        className={`host-card ${!host.detected ? "disabled" : ""}`}
                      >
                        <input
                          type="checkbox"
                          className="checkbox"
                          checked={host.installed}
                          disabled={disabled}
                          aria-label={t("接入 {0}", host.name)}
                          onChange={(event) => void toggleHost(host, event.target.checked)}
                        />
                        <div className="host-main">
                          <div className="host-top">
                            <img className="host-icon" alt="" src={agentIcon(host.id)} />
                            <span className="host-name">{host.name}</span>
                            {host.surfaces.map((surface) => (
                              <span className="surface-badge" key={surface}>
                                {SURFACE_LABEL[surface] ?? surface}
                              </span>
                            ))}
                            <span className={`status-pill ${host.status}`}>
                              {busyHost === host.id
                                ? t("写入中…")
                                : t(STATUS_LABEL[host.status] ?? host.status)}
                            </span>
                          </div>
                          {host.detected && <>
                            {check.issue && <div className="host-issue" role="status">{t(check.issue)}</div>}
                            {check.versionWarning && <div className="host-issue" role="status">{t(check.versionWarning)}</div>}
                            {host.note && <div className="host-note">{t(host.note)}</div>}
                            {host.installed && !plugin && <div className="host-controls">
                              {(host.capabilities.approval || host.capabilities.toolGate) ? (
                                <label>{t("交互模式")}<select aria-label={t("{0} 交互模式", host.name)}
                                    value={host.interactive ? "interactive" : "observe"}
                                    disabled={busy || !canWrite || !hookCommand}
                                    onChange={(event) => void toggleHost(host, true, event.target.value === "interactive")}>
                                    <option value="observe">{t("仅提醒")}</option>
                                    <option value="interactive" disabled={!canInteract}>{mode}</option>
                                  </select>
                                </label>
                              ) : <span>{t("仅提醒 · 在宿主中处理")}</span>}
                              {!check.current && <button type="button" className="ghost-btn" disabled={disabled || !hookCommand || !host.probeOk || check.disabled !== false}
                                onClick={() => void toggleHost(host, true, host.interactive)}>{t("更新 Hook")}</button>}
                            </div>}
                            <details className="host-checks">
                              <summary>{t("预检详情")}{check.version && ` · ${check.version}`}</summary>
                              <dl>
                                <dt>{t("宿主版本")}</dt><dd>{(check.version && translateDiagnostic(t, check.version)) || t("未提供版本信息，请在宿主中确认")}</dd>
                                <dt>{plugin ? t("插件清单") : t("配置文件")}</dt>
                                <dd>{!check.exists ? t("尚未创建") : check.readable ? check.valid ? t("可读取") : t("格式异常") : t("无法读取")}
                                  {plugin ? t(" · 由宿主管理") : check.writable ? t(" · 可写入") : t(" · 不可写入")}</dd>
                                {host.configPath && <><dt>{t("位置")}</dt><dd className="host-file">{host.configPath}</dd></>}
                                <dt>{plugin ? t("桥接插件") : t("Hook 条目")}</dt>
                                <dd>{!host.installed ? t("未安装") : plugin ? t("已在清单中找到") : check.current ? t("路径与条目匹配") : t("需要核对")}</dd>
                                <dt>{plugin ? t("插件启用") : t("宿主授权")}</dt>
                                <dd>{(check.approvalHint && t(check.approvalHint)) || (check.disabled ? t("已禁用") : plugin && check.disabled === false ? t("清单已启用，需重载验证") : host.installed ? t("请在宿主中确认并重载") : t("尚未确认"))}</dd>
                                <dt>{t("最近事件")}</dt><dd>{host.lastSeen ? new Date(host.lastSeen).toLocaleString(locale) : t("本次启动后尚未收到")}</dd>
                                <dt>{t("可用交互")}</dt><dd>{host.capabilities.approval || host.capabilities.toolGate ? mode : t("在宿主中处理")}</dd>
                                <dt>{t("事件")}</dt><dd>{host.events.join(" · ")}</dd>
                              </dl>
                            </details>
                          </>}
                          {host.id === "codex" && <>
                            <div className="host-controls">
                              <button type="button" className="ghost-btn" disabled={busy || checkingCodex || !hookCommand}
                                onClick={() => void checkCodex()}>{checkingCodex ? t("检测中…") : t("测试 Codex CLI 加载")}</button>
                              <span>{t("使用临时配置，不启动模型会话")}</span>
                            </div>
                            {codexCheck && <div className="host-note" role="status">{translateDiagnostic(t, codexCheck)}</div>}
                            <details className="host-checks">
                              <summary>Codex app-server · {settings.codexAppServerInteractions ? t("已开启") : t("未开启")}</summary>
                              <label className="host-bridge">
                                <input type="checkbox" checked={settings.codexAppServerInteractions}
                                  disabled={!ready || (!settings.codexAppServerInteractions && !host.probeOk)}
                                  onChange={(event) => void update({ codexAppServerInteractions: event.target.checked })} />
                                {t("接收命令审批、文件审批和提问")}</label>
                              <div className="host-note">{t("在支持 stdio 的客户端中将启动命令设为下方命令，确保客户端可找到 codex。仅适用于通过此命令启动的会话。")}</div>
                              {hookCommand && <div className="ingress-box">
                                <code>{hookCommand} --codex-app-server</code>
                                <button className="copy-btn" type="button" onClick={() => void copy(hookCommand + " --codex-app-server")}>{t("复制")}</button>
                              </div>}
                            </details>
                          </>}
                        </div>
                      </div>
                    );
                  })
                )}
              </div>
            </div>

            <div className="section">
              <div className="section-label">{t("通用 HTTP / CLI")}</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-desc" style={{ marginTop: 0, marginBottom: 9 }}>
                      {t("只监听回环地址，写入事件需要 Bearer token。任何脚本或宿主都能通过它把状态送给灵动岛。")}</div>
                    <div className="ingress-box">
                      <code>{baseUrl}</code>
                      <button type="button" className="copy-btn" onClick={() => void copy(baseUrl)}>
                        {t("复制入口地址")}</button>
                    </div>
                    <div className="ingress-box" style={{ marginTop: 7 }}>
                      <code>{baseUrl}/v1/events</code>
                      <button type="button" className="copy-btn" onClick={() => void copy(baseUrl + "/v1/events")}>
                        {t("复制事件地址")}</button>
                    </div>
                    <div className="ingress-box" style={{ marginTop: 7 }}>
                      <code>
                        {runtime
                          ? `Bearer ${runtime.token.slice(0, 8)}…${runtime.token.slice(-6)}`
                          : "Bearer …"}
                      </code>
                      <button
                        type="button"
                        className="copy-btn"
                        disabled={!runtime}
                        onClick={() => runtime && void copy(runtime.token)}
                      >
                        {t("复制 token")}</button>
                    </div>
                    {runtime && (
                      <div className="host-path" style={{ whiteSpace: "normal" }}>
                        {t("运行时信息：")}{runtime.dataDir}{t("/runtime/ingress.json（权限 0600）")}</div>
                    )}
                  </div>
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("不需要宿主也能接入")}</div>
                    <div className="row-desc">
                      {t("任何语言、任何 Agent 都可以 POST 到本地入口。完整事件类型见 docs/architecture.md。")}</div>
                  </div>
                  <button
                    type="button"
                    className="btn"
                    disabled={!runtime}
                    onClick={() => runtime && void copy(curlExample)}
                  >
                    <CopyIcon /> {t("复制 curl 示例")}</button>
                </div>
                <div className="row" style={{ paddingTop: 11, paddingBottom: 12 }}>
                  <div className="ingress-box" style={{ width: "100%" }}>
                     <code>{hookCommand || (hookError && translateDiagnostic(t, hookError)) || t("正在查找 hook 程序…")}</code>
                    <button
                      type="button"
                       className="copy-btn"
                       disabled={!hookCommand}
                       onClick={() => hookCommand && void copy(hookCommand)}
                    >
                      {t("复制")}</button>
                  </div>
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "pets" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">{t("桌宠")}</div>
                <div className="page-sub">
                  {t("选择陪你工作的伙伴。桌宠包保存在 Islet Pet 自己的数据目录中。")}</div>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void api.openPetsDir().catch((error) => showToast("error", translateDiagnostic(t, String(error))))}
                >
                  <FolderIcon /> {t("打开宠物目录")}</button>
              </div>
            </div>

            <div className="section">
              <div className="section-label">{t("显示与动效")}</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("显示桌宠")}</div>
                    <div className="row-desc">{t("跟随任务状态变化。拖动可调整位置，双击打开设置。")}</div>
                  </div>
                  <Toggle
                    checked={settings.petEnabled}
                    onChange={(value) => void update({ petEnabled: value })}
                    label={t("显示桌宠")}
                  />
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("桌宠大小")}</div>
                    <div className="row-desc">{t("当前{0}%", Math.round(settings.petScale * 100))}</div>
                  </div>
                  <input
                    type="range"
                    min={0.7}
                    max={1.2}
                    step={0.05}
                    value={settings.petScale}
                    onChange={(event) => void update({ petScale: Number(event.target.value) })}
                    aria-label={t("桌宠大小")}
                  />
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">{t("减少动态效果")}</div>
                    <div className="row-desc">{t("减小桌宠及伴侣设备的动作幅度。")}</div>
                  </div>
                  <Toggle
                    checked={settings.reducedMotion}
                    onChange={(value) => void update({ reducedMotion: value })}
                    label={t("减少动态效果")}
                  />
                </div>
              </div>
            </div>

            <div className="section">
              <div className="section-label pet-font-title">
                {t("文字大小")}<button type="button" className="pet-font-reset"
                  disabled={!ready || (settings.petBubbleFontSize === DEFAULT_PET_FONTS.petBubbleFontSize &&
                    settings.petStatusFontSize === DEFAULT_PET_FONTS.petStatusFontSize)}
                  onClick={() => void update(DEFAULT_PET_FONTS)}>{t("恢复默认字号")}</button>
              </div>
              <div className="panel">
                {([
                  ["petBubbleFontSize", t("气泡文字"), t("有一条提问等你回答"), 10, 20],
                  ["petStatusFontSize", t("状态 · 平台"), t("等你 · Codex"), 8, 16],
                ] as const).map(([field, label, sample, min, max]) => (
                  <label className="row pet-font-row" key={field}>
                    <span className="row-title">{label}</span>
                    <span className="row-main pet-font-sample" style={{ fontSize: settings[field] }} aria-hidden="true">{sample}</span>
                    <input type="range" aria-label={t("{0}字号", label)} disabled={!ready} min={min} max={max}
                      value={settings[field]} onChange={(event) => void update({ [field]: Number(event.target.value) })} />
                    <span className="pet-font-value">{settings[field]} px</span>
                  </label>
                ))}
              </div>
            </div>

            <div className="section">
              <div className="section-label">{t("桌宠图鉴 · {0}", pets.length)}</div>
              <div className="pets-grid">
                {pets.map((pack) => {
                  const selected = settings.petId === pack.id;
                  const image = petImages[pack.id];
                  return (
                    <button
                      key={pack.id}
                      type="button"
                      className={`pet-card ${selected ? "selected" : ""}`}
                      onClick={() =>
                        void update(
                          { petId: pack.id },
                          t("已选择 {0}{1}", pack.name, settings.petEnabled ? "" : t("。桌宠当前是隐藏的，可在本页开启「显示桌宠」。")),
                        )
                      }
                      title={pack.source === "builtin" && pack.description ? t(pack.description) : pack.description}
                    >
                      <div className="pet-thumb">
                        {pack.source === "builtin" ? (
                          <BuiltinThumb id={pack.id} />
                        ) : image ? (
                          <SpriteThumb image={image} />
                        ) : (
                          <SparkleIcon className="pet-thumb-placeholder" />
                        )}
                      </div>
                      <div className="pet-name">{pack.name}</div>
                      <div className="pet-source">
                        {pack.source === "builtin" ? t("内置 · 原创") : t("本机宠物包 · 兼容格式")}
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="section">
              <div className="notice">
                <InfoIcon />
                <div>
                  {t("想换宠物？将每个兼容格式的宠物包放在宠物目录的独立子目录中。默认目录是")}<code>~/.islet-pet/pets/</code>{t("。桌宠包只从应用自己的目录加载。兼容 1536×1872（9 行）与 1536×2288（11 行）的 spritesheet，映射 9 种状态动画。")}</div>
              </div>
            </div>
          </>
        )}

        {tab === "devices" && <DeviceSettings />}

        <div hidden={tab !== "about"}>
          {ready && <UpdateSettings active={tab === "about"} onAvailability={setUpdateAvailable} onInstalling={setInstalling} version={runtime?.version} proxy={settings.updateProxy ?? { mode: "system" }} channel={settings.updateChannel ?? "stable"} autoCheck={settings.autoUpdateCheck ?? true} save={save} />}
          <div className="section">
            <div className="section-label">{t("本机信息")}</div>
            <div className="panel">
              <div className="row">
                <div className="row-main">
                  <div className="row-title">{t("本地入口")}</div>
                  <div className="row-desc">{baseUrl}</div>
                </div>
                <button
                  type="button"
                  className="btn"
                  onClick={() => void copy(`${baseUrl}/v1/health`)}
                >
                  <CopyIcon /> {t("复制健康检查地址")}</button>
              </div>
              <div className="row">
                <div className="row-main">
                  <div className="row-title">{t("数据目录")}</div>
                  <div className="row-desc">{runtime?.dataDir ?? "~/.islet-pet"}</div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </main>

      {toast && <div className={`toast ${toast.kind}`}>{translateDiagnostic(t, toast.text)}</div>}
      {!ready && <div className="toast">{t("正在读取设置…")}</div>}
    </div>
  );
}
