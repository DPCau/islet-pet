import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, nativeMacWindows } from "../lib/api";
import { drawBuiltinPet } from "../lib/builtinPets";
import { HOST_IDS, HOST_LABEL } from "../lib/hostLabels";
import { useSettings } from "../lib/useSettings";
import { DeviceSettings } from "./DeviceSettings";
import type {
  HostDescriptor,
  IslandDisplay,
  IslandDisplaySettings,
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
  SettingsIcon,
  ShieldIcon,
  SlidersIcon,
  SparkleIcon,
  TerminalIcon,
  WrenchIcon,
} from "../components/Icons";

type Tab = "general" | "hosts" | "pets" | "devices" | "about";
type Toast = { kind: "ok" | "error"; text: string };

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
  { id: "hosts", label: "接入", icon: <WrenchIcon /> },
  { id: "pets", label: "桌宠", icon: <PawIcon /> },
  { id: "devices", label: "设备", icon: <ShieldIcon /> },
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

  const save = (patch: IslandDisplaySettings, reset = false) => {
    const next = reset ? { visible: prefs.visible, expandMode: prefs.expandMode } : { ...prefs, ...patch };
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

  const slider = (field: "width" | "height" | "offset" | "radius" | "wing" | "down", label: string,
    fallback: number, min: number, max: number) => (
    <label className="row" key={field}>
      <span className="row-main">
        <span className="row-title">{label}</span>
        <span className="row-desc"> {Math.round(prefs[field] ?? fallback)} 点</span>
      </span>
      <input type="range" value={prefs[field] ?? Math.round(fallback)} min={min} max={max}
        disabled={!ready} onChange={(event) => save({ [field]: Number(event.target.value) })} />
    </label>
  );

  return (
    <div className="section island-display-settings">
      <div className="section-label">灵动岛 · 显示器</div>
      <div className="panel">
        <div className="row">
          <label className="row-title" htmlFor="island-display">显示器</label>
          <select id="island-display" value={id} onChange={(event) => setSelected(event.target.value)}>
            {screens.map((screen) => (
              <option key={screen.id} value={screen.id}>
                {screen.name} · {screen.frame.w} × {screen.frame.h}{screen.id === preferred?.id ? " · 优先" : ""}
              </option>
            ))}
          </select>
        </div>
        <div className="row">
          <div className="row-title">在此屏显示</div>
          <Toggle label="在此屏显示" checked={prefs.visible ?? true} onChange={(visible) => save({ visible })} />
        </div>
        <div className="row">
          <div className="row-main">
            <label className="row-title" htmlFor="island-expand-mode">详情展开方式</label>
            <div className="row-desc">悬停展开可先预览，点击详情后固定。</div>
          </div>
          <select id="island-expand-mode" value={prefs.expandMode ?? "hover"} disabled={!ready}
            onChange={(event) => save({ expandMode: event.target.value === "click" ? "click" : "hover" })}>
            <option value="hover">悬停展开</option>
            <option value="click">点击展开</option>
          </select>
        </div>
        <div className="row"><div className="row-title">{camera ? "刘海校准" : "菜单栏胶囊"}</div></div>
        {slider("width", "宽度", camera?.w ?? 180, 80, 480)}
        {slider("height", "高度", camera?.h ?? Math.max(16, display.bar - 4), 16, 80)}
        {slider("offset", "水平中心偏移", 0, -160, 160)}
        {slider("radius", "圆角半径", camera ? 12 : Math.max(16, display.bar - 4) / 2, 0, 32)}
        {camera && <>
          <div className="row"><div className="row-title">状态伸出尺寸</div></div>
          {slider("wing", "左右各伸出", 56, 0, 144)}
          {slider("down", "向下伸出", 4, 0, 48)}
        </>}
        <div className="row">
          <button type="button" className="ghost-btn" disabled={!ready} onClick={() => save({}, true)}>恢复自动尺寸</button>
          <button type="button" className="ghost-btn primary" disabled={!settings.islandEnabled || prefs.visible === false}
            onClick={() => void api.showIsland(id).catch(onError)}>在此屏打开详情</button>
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
    ctx.scale(80 / 240, 86 / 260);
    drawBuiltinPet(id, ctx, 240, 260, 0, "idle", true);
    ctx.restore();
  }, [id]);
  return <canvas ref={ref} width={80} height={86} />;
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
  const { settings, ready, save } = useSettings();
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

  const copy = useCallback(
    async (text: string) => {
      try {
        await navigator.clipboard.writeText(text);
        showToast("ok", "已复制到剪贴板");
      } catch {
        showToast("error", "复制失败，请手动选择文本");
      }
    },
    [showToast],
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
      showToast("error", `检测宿主失败：${String(error)}`);
    } finally {
      setHostsLoading(false);
    }
  }, [showToast]);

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
  }, [refreshHosts]);

  useEffect(() => {
    if (tab === "hosts") void refreshHosts();
  }, [tab, refreshHosts]);

  const update = async (patch: SettingsPatch, okText?: string) => {
    try {
      await save(patch);
      if (okText) showToast("ok", okText);
    } catch (error) {
      showToast("error", `保存失败：${String(error)}`);
    }
  };

  const toggleHost = async (host: HostDescriptor, enabled: boolean, interactive = false) => {
    setBusyHost(host.id);
    try {
      const updated = await api.setHost(host.id, enabled, interactive);
      setHosts((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      if (enabled) {
        showToast("ok", `已更新 ${host.name} 配置。请到宿主确认并重载。`);
      } else {
        showToast("ok", `已移除 ${host.name} 的 islet-pet 条目。`);
      }
    } catch (error) {
      showToast("error", String(error));
    } finally {
      setBusyHost(null);
    }
  };

  const demo = async (kind: string) => {
    try {
      await api.demo(kind);
    } catch (error) {
      showToast("error", String(error));
    }
  };

  const baseUrl = runtime ? runtime.ingressUrl : "http://127.0.0.1:47321";
  const curlExample = runtime
    ? `curl -sS -X POST '${baseUrl}/v1/events' \\\n  -H 'Authorization: Bearer ${runtime.token}' \\\n  -H 'Content-Type: application/json' \\\n  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"任务完成"}}'`
    : "";

  return (
    <div className="settings-root">
      <aside className="settings-sidebar">
        <div className="brand">
          <div className="brand-mark">i</div>
          <div>
            <div className="brand-name">Islet Pet</div>
            <div className="brand-tag">island · companion</div>
          </div>
        </div>
        <nav className="nav" aria-label="设置导航">
          {NAV.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`nav-item ${tab === item.id ? "active" : ""}`}
              onClick={() => setTab(item.id)}
            >
              {item.icon}
              {item.label}
            </button>
          ))}
        </nav>
        <div className="sidebar-foot">
          本地优先 · 无账号 · 无遥测
          <br />
          v{runtime?.version ?? "0.1.0"} · M1
        </div>
      </aside>

      <main className="settings-main">
        {tab === "general" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">潮汐控制台</div>
                <div className="page-sub">
                  调整灵动岛和桌宠的显示方式。所有设置只保存在本机，随时可以关掉它们。
                </div>
              </div>
            </div>

            <div className="section">
              <div className="section-label">窗口</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">灵动岛</div>
                    <div className="row-desc">贴在屏幕顶部，展开可看进度、提问与最近动态。</div>
                  </div>
                  <Toggle
                    checked={settings.islandEnabled}
                    onChange={(value) => void update({ islandEnabled: value })}
                    label="显示灵动岛"
                  />
                </div>
                {native && <div className="row">
                  <div className="row-main">
                    <div className="row-title">空闲时隐藏灵动岛</div>
                    <div className="row-desc">有任务或提醒时出现，也可从显示器设置打开详情。</div>
                  </div>
                  <Toggle checked={settings.islandIdleHidden ?? false} label="空闲时隐藏灵动岛"
                    onChange={(value) => void update({ islandIdleHidden: value })} />
                </div>}
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">桌宠</div>
                    <div className="row-desc">桌面右下角的小伙伴，会跟随 AI 的状态变化。拖拽可以换位置。</div>
                  </div>
                  <Toggle
                    checked={settings.petEnabled}
                    onChange={(value) => void update({ petEnabled: value })}
                    label="显示桌宠"
                  />
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">减少动态效果</div>
                    <div className="row-desc">降低桌宠动画幅度。</div>
                  </div>
                  <Toggle
                    checked={settings.reducedMotion}
                    onChange={(value) => void update({ reducedMotion: value })}
                    label="减少动态效果"
                  />
                </div>
              </div>
            </div>

            <div className="section island-display-settings">
              <div className="section-label">灵动岛 · 状态展示</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main row-title">显示 Agent 图标</div>
                  <Toggle label="显示 Agent 图标" checked={settings.islandShowAgentIcons}
                    onChange={(islandShowAgentIcons) => void update({ islandShowAgentIcons })} />
                </div>
                <div className="row">
                  <fieldset className="island-icon-platforms" disabled={!ready || !settings.islandShowAgentIcons}>
                    <legend className="row-title">显示平台</legend>
                    {HOST_IDS.map((host) => (
                      <label key={host}>
                        <input type="checkbox" checked={settings.islandIconHosts.includes(host)}
                          onChange={(event) => {
                            const hosts = settings.islandIconHosts;
                            const islandIconHosts = event.target.checked ? [...hosts, host] : hosts.filter((item) => item !== host);
                            void update({ islandIconHosts });
                          }} />
                        {host === "generic" ? "通用 Agent" : HOST_LABEL[host]}
                      </label>
                    ))}
                  </fieldset>
                </div>
                <label className="row">
                  <span className="row-main">
                    <span className="row-title">状态轮换间隔</span>
                    <span className="row-desc">{settings.islandRotationSeconds} 秒</span>
                  </span>
                  <input type="range" min={2} max={30} step={1} disabled={!ready}
                    value={settings.islandRotationSeconds}
                    onChange={(event) => void update({ islandRotationSeconds: Number(event.target.value) })} />
                </label>
              </div>
            </div>

            {native && <div className="section">
              <div className="section-label">灵动岛动效</div>
              <div className="panel island-display-settings">
                <div className="row">
                  <label className="row-main row-title" htmlFor="island-motion">动画效果</label>
                  <select id="island-motion" value={settings.islandMotion} disabled={!ready}
                    onChange={(event) => void update({ islandMotion: event.target.value as IslandMotion })}>
                    <option value="spring">轻弹</option>
                    <option value="reduced">减弱</option>
                    <option value="off">关闭</option>
                  </select>
                </div>
                <div className="row">
                  <div className="row-main row-title">跟随系统减弱动态效果</div>
                  <Toggle label="跟随系统减弱动态效果" checked={settings.islandFollowSystemMotion}
                    onChange={(value) => void update({ islandFollowSystemMotion: value })} />
                </div>
                <div className="row">
                  <div className="row-main row-title">低电量模式下关闭动画</div>
                  <Toggle label="低电量模式下关闭动画" checked={settings.islandDisableMotionOnLowPower}
                    onChange={(value) => void update({ islandDisableMotionOnLowPower: value })} />
                </div>
              </div>
            </div>}

            <div className="section">
              <div className="section-label">外观</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">桌宠大小</div>
                    <div className="row-desc">当前 {Math.round(settings.petScale * 100)}%</div>
                  </div>
                  <input
                    type="range"
                    min={0.7}
                    max={1.2}
                    step={0.05}
                    value={settings.petScale}
                    onChange={(event) => void update({ petScale: Number(event.target.value) })}
                    aria-label="桌宠大小"
                    style={{ width: 180, accentColor: "var(--mint)" }}
                  />
                </div>
                {!native && <div className="row">
                  <div className="row-main">
                    <div className="row-title">灵动岛距顶部</div>
                    <div className="row-desc">当前设置 {Math.round(settings.islandTopOffset)} px</div>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={120}
                    step={2}
                    value={settings.islandTopOffset}
                    onChange={(event) => void update({ islandTopOffset: Number(event.target.value) })}
                    aria-label="灵动岛距顶部"
                    style={{ width: 180, accentColor: "var(--mint)" }}
                  />
                </div>}
              </div>
            </div>

            {native && <IslandDisplayControls settings={settings} ready={ready} onError={islandError} />}

            <div className="section">
              <div className="section-label">本地入口 · 通用 HTTP</div>
              <div className="panel" style={{ padding: 14 }}>
                <div className="row-desc" style={{ marginTop: 0, marginBottom: 9 }}>
                  只监听回环地址，写入事件需要 Bearer token。任何脚本或宿主都能通过它把状态送给灵动岛。
                </div>
                <div className="ingress-box">
                  <code>{baseUrl}/v1/events</code>
                  <button type="button" className="copy-btn" onClick={() => void copy(baseUrl)}>
                    复制地址
                  </button>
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
                    onClick={() => runtime && void copy(runtime.token)}
                  >
                    复制 token
                  </button>
                </div>
                {runtime && (
                  <div className="host-path" style={{ whiteSpace: "normal" }}>
                    运行时信息：{runtime.dataDir}/runtime/ingress.json（权限 0600）
                  </div>
                )}
              </div>
            </div>

            <div className="section">
              <div className="section-label">演示</div>
              <div className="panel">
                <div className="row" style={{ flexWrap: "wrap", gap: 7 }}>
                  <button type="button" className="btn primary" onClick={() => void demo("prompt")}>
                    <PlayIcon /> 开始一个任务
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("progress")}>
                    推进到 64%
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("question")}>
                    <ChatIcon /> 向你提问
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("permission")}>
                    <ShieldIcon /> 请求授权
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("complete")}>
                    <CheckIcon /> 完成
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("fail")}>
                    <AlertIcon /> 失败
                  </button>
                  <button type="button" className="btn" onClick={() => void demo("reset")}>
                    重置演示
                  </button>
                </div>
                <div className="row">
                  <div className="row-desc" style={{ marginTop: 0 }}>
                    演示事件以 Codex CLI 的名义发送，不会触碰任何真实宿主。
                  </div>
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "hosts" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">接入 AI 宿主</div>
                <div className="page-sub">
                  勾选宿主开启提醒，再按需开启逐次交互。改动前自动备份已有配置。
                </div>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void refreshHosts()}
                  disabled={hostsLoading || busyHost !== null}
                >
                  <RefreshIcon /> {hostsLoading ? "检测中…" : "重新检测"}
                </button>
              </div>
            </div>

            <div className="section">
              <div className="notice">
                <ShieldIcon />
                <div>
                  <strong>{hostsLoading ? "正在检查本地入口…" : hosts[0]?.probeOk ? "Hook 已通过本地鉴权" : "本地 Hook 待检查"}</strong>
                  <div>{hookError || (hosts[0]?.probeOk
                    ? "在宿主中确认并重载 Hook，发起一次会话后重新检测，即可核对事件是否到达。"
                    : "请检查 islet-hook 的执行权限和应用运行状态。")}</div>
                </div>
              </div>
            </div>

            <div className="section">
              <div className="section-label">宿主 · {hosts.length}</div>
              <div className="panel">
                {hosts.length === 0 ? (
                  <div className="row">
                    <div className="row-desc" style={{ marginTop: 0 }}>
                      {hostsLoading ? "正在检测…" : "没有检测到任何宿主。应用仍然可以独立运行。"}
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
                    const mode = host.capabilities.toolGate ? "每次调用工具前确认"
                      : host.capabilities.answer ? "逐次审批与作答" : "逐次审批";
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
                          aria-label={`接入 ${host.name}`}
                          onChange={(event) => void toggleHost(host, event.target.checked)}
                        />
                        <div className="host-main">
                          <div className="host-top">
                            <span className="host-name">{host.name}</span>
                            {host.surfaces.map((surface) => (
                              <span className="surface-badge" key={surface}>
                                {SURFACE_LABEL[surface] ?? surface}
                              </span>
                            ))}
                            <span className={`status-pill ${host.status}`}>
                              {busyHost === host.id
                                ? "写入中…"
                                : STATUS_LABEL[host.status] ?? host.status}
                            </span>
                          </div>
                          {host.detected && <>
                            {check.issue && <div className="host-issue" role="status">{check.issue}</div>}
                            {check.versionWarning && <div className="host-issue" role="status">{check.versionWarning}</div>}
                            {host.note && <div className="host-note">{host.note}</div>}
                            {host.installed && !plugin && <div className="host-controls">
                              {(host.capabilities.approval || host.capabilities.toolGate) ? (
                                <label>交互模式
                                  <select aria-label={`${host.name} 交互模式`}
                                    value={host.interactive ? "interactive" : "observe"}
                                    disabled={busy || !canWrite || !hookCommand}
                                    onChange={(event) => void toggleHost(host, true, event.target.value === "interactive")}>
                                    <option value="observe">仅提醒</option>
                                    <option value="interactive" disabled={!canInteract}>{mode}</option>
                                  </select>
                                </label>
                              ) : <span>仅提醒 · 在宿主中处理</span>}
                              {!check.current && <button type="button" className="ghost-btn" disabled={disabled || !hookCommand || !host.probeOk || check.disabled !== false}
                                onClick={() => void toggleHost(host, true, host.interactive)}>更新 Hook</button>}
                            </div>}
                            <details className="host-checks">
                              <summary>预检详情{check.version && ` · ${check.version}`}</summary>
                              <dl>
                                <dt>宿主版本</dt><dd>{check.version || "未提供版本信息，请在宿主中确认"}</dd>
                                <dt>{plugin ? "插件清单" : "配置文件"}</dt>
                                <dd>{!check.exists ? "尚未创建" : check.readable ? check.valid ? "可读取" : "格式异常" : "无法读取"}
                                  {plugin ? " · 由宿主管理" : check.writable ? " · 可写入" : " · 不可写入"}</dd>
                                {host.configPath && <><dt>位置</dt><dd className="host-file">{host.configPath}</dd></>}
                                <dt>{plugin ? "桥接插件" : "Hook 条目"}</dt>
                                <dd>{!host.installed ? "未安装" : plugin ? "已在清单中找到" : check.current ? "路径与条目匹配" : "需要核对"}</dd>
                                <dt>{plugin ? "插件启用" : "宿主授权"}</dt>
                                <dd>{check.approvalHint || (check.disabled ? "已禁用" : plugin && check.disabled === false ? "清单已启用，需重载验证" : host.installed ? "请在宿主中确认并重载" : "尚未确认")}</dd>
                                <dt>最近事件</dt><dd>{host.lastSeen ? new Date(host.lastSeen).toLocaleString("zh-CN") : "本次启动后尚未收到"}</dd>
                                <dt>可用交互</dt><dd>{host.capabilities.approval || host.capabilities.toolGate ? mode : "在宿主中处理"}</dd>
                                <dt>事件</dt><dd>{host.events.join(" · ")}</dd>
                              </dl>
                            </details>
                          </>}
                          {host.id === "codex" && <>
                            <div className="host-controls">
                              <button type="button" className="ghost-btn" disabled={busy || checkingCodex || !hookCommand}
                                onClick={() => void checkCodex()}>{checkingCodex ? "检测中…" : "测试 Codex CLI 加载"}</button>
                              <span>使用临时配置，不启动模型会话</span>
                            </div>
                            {codexCheck && <div className="host-note" role="status">{codexCheck}</div>}
                            <details className="host-checks">
                              <summary>Codex app-server · {settings.codexAppServerInteractions ? "已开启" : "未开启"}</summary>
                              <label className="host-bridge">
                                <input type="checkbox" checked={settings.codexAppServerInteractions}
                                  disabled={!ready || (!settings.codexAppServerInteractions && !host.probeOk)}
                                  onChange={(event) => void update({ codexAppServerInteractions: event.target.checked })} />
                                接收命令审批、文件审批和提问
                              </label>
                              <div className="host-note">在支持 stdio 的客户端中将启动命令设为下方命令，确保客户端可找到 codex。仅适用于通过此命令启动的会话。</div>
                              {hookCommand && <div className="ingress-box">
                                <code>{hookCommand} --codex-app-server</code>
                                <button className="copy-btn" type="button" onClick={() => void copy(hookCommand + " --codex-app-server")}>复制</button>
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
              <div className="section-label">通用 HTTP / CLI</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">不需要宿主也能接入</div>
                    <div className="row-desc">
                      任何语言、任何 Agent 都可以 POST 到本地入口。完整事件类型见 docs/architecture.md。
                    </div>
                  </div>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => runtime && void copy(curlExample)}
                  >
                    <CopyIcon /> 复制 curl 示例
                  </button>
                </div>
                <div className="row" style={{ paddingTop: 11, paddingBottom: 12 }}>
                  <div className="ingress-box" style={{ width: "100%" }}>
                     <code>{hookCommand || hookError || "正在查找 hook 程序…"}</code>
                    <button
                      type="button"
                       className="copy-btn"
                       disabled={!hookCommand}
                       onClick={() => hookCommand && void copy(hookCommand)}
                    >
                      复制
                    </button>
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
                <div className="page-title">桌宠图鉴</div>
                <div className="page-sub">
                  选择陪你工作的伙伴。桌宠包保存在 Islet Pet 自己的数据目录中。
                </div>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void api.openPetsDir().catch((error) => showToast("error", String(error)))}
                >
                  <FolderIcon /> 打开宠物目录
                </button>
              </div>
            </div>

            <div className="section">
              <div className="section-label">可用伙伴 · {pets.length}</div>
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
                          `已选择 ${pack.name}${settings.petEnabled ? "" : "。桌宠当前是隐藏的，去「通用」打开。"}`,
                        )
                      }
                      title={pack.description}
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
                        {pack.source === "builtin" ? "内置 · 原创" : "本机宠物包 · 兼容格式"}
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
                  想换宠物？将每个兼容格式的宠物包放在宠物目录的独立子目录中。默认目录是
                  <code>~/.islet-pet/pets/</code>。桌宠包只从应用自己的目录加载。兼容 1536×1872（9 行）与 1536×2288（11 行）的
                  spritesheet，映射 9 种状态动画。
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "devices" && <DeviceSettings />}

        {tab === "about" && (
          <>
            <div className="page-head">
              <div>
                <div className="page-title">关于 Islet Pet</div>
                <div className="page-sub">一个把 AI 宿主的状态、提问和进度放到桌面上的小工具。</div>
              </div>
            </div>

            <div className="about-hero">
              <div className="about-title">兼容，但不依赖。</div>
              <div className="about-sub">
                Islet Pet 不要求你只用一个 AI 工具。Claude Code、Codex、WorkBuddy、CodeBuddy、Gemini CLI、Antigravity、
                DeepSeek Harness 都可以接入。没有安装宿主时，桌宠和灵动岛也能独立使用。
              </div>
              <ul className="principle-list">
                <li>本地优先：事件、设置、宠物都留在这台电脑上，没有账号和遥测。</li>
                <li>不破坏宿主：只增删自己带标记的 hook，写前备份，随时可撤销。</li>
                <li>安全入口：HTTP 只监听 127.0.0.1，写入事件需要运行时 token。</li>
                <li>可独立运行：内置原创桌宠 iPets-default 和 iPets-round，不依赖任何宿主或素材包。</li>
              </ul>
            </div>

            <div className="section" style={{ marginTop: 22 }}>
              <div className="section-label">版本与运行信息</div>
              <div className="panel">
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">Islet Pet M1</div>
                    <div className="row-desc">版本 {runtime?.version ?? "0.1.0"} · Tauri 2 / Rust / React</div>
                  </div>
                  <span className="surface-badge">MVP</span>
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">本地入口</div>
                    <div className="row-desc">{baseUrl}</div>
                  </div>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => void copy(`${baseUrl}/v1/health`)}
                  >
                    <CopyIcon /> 复制健康检查地址
                  </button>
                </div>
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">数据目录</div>
                    <div className="row-desc">{runtime?.dataDir ?? "~/.islet-pet"}</div>
                  </div>
                </div>
              </div>
            </div>

            <div className="section">
              <div className="section-label">已知限制</div>
              <div className="panel">
                <div className="row">
                  <div className="row-desc" style={{ marginTop: 0 }}>
                    原生 Hook 默认仅提醒。可在「接入」中按宿主启用逐次交互。DeepSeek Harness 需单独启用桥接插件。
                    请求超时、取消或校验失败时会拒绝或中止，实际执行结果以宿主记录为准。
                  </div>
                </div>
              </div>
            </div>
          </>
        )}
      </main>

      {toast && <div className={`toast ${toast.kind}`}>{toast.text}</div>}
      {!ready && <div className="toast">正在读取设置…</div>}
    </div>
  );
}
