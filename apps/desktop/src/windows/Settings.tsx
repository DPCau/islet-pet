import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { drawNori } from "../lib/nori";
import { useSettings } from "../lib/useSettings";
import type {
  HostDescriptor,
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

type Tab = "general" | "hosts" | "pets" | "about";
type Toast = { kind: "ok" | "error"; text: string };

const STATUS_LABEL: Record<string, string> = {
  connected: "已接入",
  not_installed: "未接入",
  not_detected: "未安装",
  needs_review: "待宿主确认",
  unsupported: "需插件",
  error: "配置异常",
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

function NoriThumb() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = ref.current?.getContext("2d");
    if (!ctx) return;
    ctx.save();
    ctx.scale(80 / 240, 86 / 260);
    drawNori(ctx, 240, 260, 0, "idle", true);
    ctx.restore();
  }, []);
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
  const [hookError, setHookError] = useState("");
  const [toast, setToast] = useState<Toast | null>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const showToast = useCallback((kind: Toast["kind"], text: string) => {
    setToast({ kind, text });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3600);
  }, []);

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
      setHosts(await api.hosts());
    } catch (error) {
      showToast("error", `检测宿主失败：${String(error)}`);
    } finally {
      setHostsLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    api.runtime().then(setRuntime).catch(() => undefined);
    api.hookCommand().then(setHookCommand).catch((error) => setHookError(String(error)));
    void refreshHosts();
    api
      .pets()
      .then(async (list) => {
        setPets(list);
        const images: Record<string, PetImage> = {};
        for (const pack of list) {
          if (pack.source !== "codex") continue;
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

  const update = async (patch: SettingsPatch, okText?: string) => {
    try {
      await save(patch);
      if (okText) showToast("ok", okText);
    } catch (error) {
      showToast("error", `保存失败：${String(error)}`);
    }
  };

  const toggleHost = async (host: HostDescriptor, enabled: boolean) => {
    setBusyHost(host.id);
    try {
      const updated = await api.setHost(host.id, enabled);
      setHosts((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      if (enabled) {
        showToast(
          "ok",
          updated.status === "needs_review"
            ? `已写入 ${host.name}。请到宿主面板确认后重载。`
            : `已接入 ${host.name}。`,
        );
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
                    <div className="row-desc">屏幕顶部居中的状态胶囊。点击展开，显示进度、提问与最近动态。</div>
                  </div>
                  <Toggle
                    checked={settings.islandEnabled}
                    onChange={(value) => void update({ islandEnabled: value })}
                    label="显示灵动岛"
                  />
                </div>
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
                    <div className="row-desc">降低桌宠动画与界面过渡的幅度，适合长时间专注。</div>
                  </div>
                  <Toggle
                    checked={settings.reducedMotion}
                    onChange={(value) => void update({ reducedMotion: value })}
                    label="减少动态效果"
                  />
                </div>
              </div>
            </div>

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
                <div className="row">
                  <div className="row-main">
                    <div className="row-title">灵动岛距顶部</div>
                    <div className="row-desc">macOS 会自动避开菜单栏；当前设置 {Math.round(settings.islandTopOffset)} px</div>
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
                </div>
              </div>
            </div>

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
                  勾选即接入，取消即移除。我们只写入带 <code>islet-pet</code> 标记的 hook
                  条目，不会改动你的其它配置；每次写入前都会自动备份。
                </div>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn"
                  onClick={() => void refreshHosts()}
                  disabled={hostsLoading}
                >
                  <RefreshIcon /> {hostsLoading ? "检测中…" : "重新检测"}
                </button>
              </div>
            </div>

            <div className="section">
              <div className="notice">
                <ShieldIcon />
                <div>
                  <strong>安全写入</strong>：备份保存在 {runtime?.dataDir ?? "~/.islet-pet"}
                  /backups/。宿主未安装时不会创建任何文件。写入只在你点击复选框时发生；当前处于{" "}
                  <strong>观测 / 提醒模式</strong>，不会代替宿主作答或授权。安装并启用
                  DeepSeek Harness 的 Host-only 桥接插件后，它会把提问与<strong>逐次</strong>
                  权限请求显示在这里，由你逐次选择，不提供“始终允许”。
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
                    const disabled = !host.detected || host.id === "dsh" || busyHost === host.id;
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
                          {host.note && <div className="host-note">{host.note}</div>}
                          {host.configPath && (
                            <div className="host-path" title={host.configPath}>
                              {host.configPath}
                            </div>
                          )}
                          <div className="cap-row">
                            <span className={`cap ${host.capabilities.observe ? "on" : ""}`}>观测</span>
                            <span className={`cap ${host.capabilities.notify ? "on" : ""}`}>提醒</span>
                            <span className={`cap ${host.capabilities.answer ? "on" : ""}`}>作答</span>
                            {host.events.slice(0, 4).map((event) => (
                              <span className="cap" key={event}>
                                {event}
                              </span>
                            ))}
                            {host.events.length > 4 && (
                              <span className="cap">+{host.events.length - 4}</span>
                            )}
                          </div>
                          {host.id === "dsh" && (
                            <div className="host-note" style={{ color: "var(--violet)" }}>
                              DeepSeek Harness 通过单独的 Host-only 桥接插件接入。请在
                              DeepSeek Harness 的插件管理中安装本仓库的
                              integrations/deepseek-harness（或运行 dsh plugin），启用后重载或重启。
                              本应用只检测插件是否存在，不代写其配置，因此复选框保持禁用。
                            </div>
                          )}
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
                  选择陪你工作的伙伴。会读取本机 Codex 宠物包（只读），不会修改或移动它们。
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
                          <NoriThumb />
                        ) : image ? (
                          <SpriteThumb image={image} />
                        ) : (
                          <SparkleIcon className="pet-thumb-placeholder" />
                        )}
                      </div>
                      <div className="pet-name">{pack.name}</div>
                      <div className="pet-source">
                        {pack.source === "builtin" ? "内置 · 原创" : "Codex 宠物包 · 只读"}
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
                  想换宠物？把 Codex 宠物包放进 <code>~/.codex/pets/&lt;id&gt;/</code>
                  ，回到这里刷新即可。兼容 1536×1872（9 行）与 1536×2288（11 行）的
                  spritesheet，映射 9 种状态动画。
                </div>
              </div>
            </div>
          </>
        )}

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
                Islet Pet 不要求你只用一个 AI 工具。Claude Code、Codex、WorkBuddy、Antigravity、
                DeepSeek Harness 都可以接入；一个都没装时，它仍然是一只安静的桌宠和一个好看的灵动岛。
              </div>
              <ul className="principle-list">
                <li>本地优先：事件、设置、宠物都留在这台电脑上，没有账号和遥测。</li>
                <li>不破坏宿主：只增删自己带标记的 hook，写前备份，随时可撤销。</li>
                <li>安全入口：HTTP 只监听 127.0.0.1，写入事件需要运行时 token。</li>
                <li>可独立运行：内置原创桌宠 Nori，不依赖任何宿主或素材包。</li>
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
                    宿主 hook 只转发状态，不会代替宿主作答或授权。DeepSeek Harness 的提问与逐次授权仅在单独安装并启用
                    Host-only 桥接插件后可用；插件会把每次请求显示在 Islet Pet 中，由你逐次选择，不提供“始终允许”。应用未运行或插件未启用时，请求由 DeepSeek Harness
                    自身处理；等待超时、被取消或回答校验失败时，插件不会自动允许或编造答案，对应调用会失败或中止。是否执行以 DeepSeek Harness 后续记录为准。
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
