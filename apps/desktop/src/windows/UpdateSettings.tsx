import { translateDiagnostic } from "../lib/i18n";
import { useTranslation } from "../lib/useLocalization";
import { useEffect, useRef, useState } from "react";
import { api, onUpdateAvailable, onUpdateProgress } from "../lib/api";
import type { GatekeeperStatus, SettingsPatch, UpdateChannel, UpdateInfo, UpdateProgress, UpdateProxy } from "../lib/types";
import { AlertIcon, CheckIcon, ExternalIcon, IsletMark, RefreshIcon, ShieldIcon } from "../components/Icons";

interface Props {
  version?: string;
  active: boolean;
  onAvailability: (available: boolean) => void;
  onInstalling: (installing: boolean) => void;
  proxy: UpdateProxy;
  channel: UpdateChannel;
  autoCheck: boolean;
  save: (patch: SettingsPatch) => Promise<void>;
}

export function UpdateSettings({ active, onAvailability, onInstalling, version, proxy, channel, autoCheck, save }: Props) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<UpdateProxy | null>(null);
  const [busy, setBusy] = useState<"save" | "check" | "install" | null>(null);
  const [result, setResult] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [gatekeeper, setGatekeeper] = useState<GatekeeperStatus | null>(null);
  const current = draft ?? proxy;

  const [confirmPolicy, setConfirmPolicy] = useState<boolean | null>(null);
  const [policyError, setPolicyError] = useState("");
  const [deferred, setDeferred] = useState(false);
  const job = useRef("");
  const editing = useRef(false);
  const revision = useRef(0);
  const policyRead = useRef(0);

  useEffect(() => { onAvailability(!!result?.available); }, [result, onAvailability]);
  useEffect(() => {
    let disposed = false;
    const cleanup: Array<() => void> = [];
    const register = (off: () => void) => { if (disposed) off(); else cleanup.push(off); };
    const receive = (info: UpdateInfo) => {
      if (disposed || editing.current || job.current || info.channel !== channel || !autoCheck) return;
      revision.current++;
      setResult(info.available ? info : null);
      setDeferred(false);
      setError("");
    };
    void onUpdateAvailable(receive).then(register).catch(() => undefined);
    void onUpdateProgress((next) => {
      if (!disposed && job.current === next.id) setProgress(next);
    }).then(register).catch(() => undefined);
    const initial = revision.current;
    void api.availableUpdate().then((info) => {
      if (info && revision.current === initial) receive(info);
    }).catch(() => undefined);
    return () => { disposed = true; cleanup.forEach((off) => off()); };
  }, [channel, autoCheck]);

  async function refreshPolicy() {
    const request = ++policyRead.current;
    try {
      const status = await api.gatekeeperStatus();
      if (request === policyRead.current) setGatekeeper(status);
    } catch {
      if (request === policyRead.current) setGatekeeper({ enabled: null, supported: false, message: "无法读取系统安全状态" });
    }
  }
  useEffect(() => {
    if (!active) { setConfirmPolicy(null); return; }
    const refresh = () => { setConfirmPolicy(null); void refreshPolicy(); };
    refresh();
    window.addEventListener("focus", refresh);
    return () => { window.removeEventListener("focus", refresh); policyRead.current++; };
  }, [active, t]);

  function clearResult() {
    revision.current++;
    setResult(null);
    setDeferred(false);
    setProgress(null);
    setError("");
    setSaved(false);
  }

  function edit(next: UpdateProxy) {
    editing.current = true;
    setDraft(next);
    clearResult();
  }

  async function apply(next: UpdateProxy | null, check: boolean, patch?: SettingsPatch) {
    if (busy) return;
    let dirty = !!draft || !!next;
    editing.current = true;
    setBusy(check ? "check" : "save");
    clearResult();
    try {
      if (patch) await save(patch);
      if (next) {
        await save({ updateProxy: next.mode === "manual" ? { mode: "manual", address: next.address.trim() } : next });
        dirty = false;
        setDraft(null);
        setSaved(!check);
      }
      if (check) {
        const request = revision.current;
        const info = await api.checkForUpdates();
        if (request === revision.current) setResult(info);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      editing.current = dirty;
      setBusy(null);
    }
  }

  function changeMode(mode: UpdateProxy["mode"]) {
    if (mode === "manual") edit(proxy.mode === "manual" ? proxy : { mode, address: "" });
    else { edit({ mode }); void apply({ mode }, false); }
  }

  async function install() {
    if (busy || draft || !result?.installable) return;
    job.current = result.id;
    onInstalling(true);
    setBusy("install");
    setError("");
    setProgress({ id: result.id, phase: "checking", downloaded: 0, total: null });
    try {
      await api.installUpdate(result.id);
    } catch (e) {
      job.current = "";
      setError(String(e));
      setProgress(null);
      onInstalling(false);
      setBusy(null);
    }
  }

  async function toggleGatekeeper(allow: boolean) {
    if (busy || gatekeeper?.enabled !== allow || allow !== confirmPolicy) return;
    setBusy("save");
    setPolicyError("");
    setConfirmPolicy(null);
    try {
      const after = await api.setGatekeeperAllowAll(allow);
      policyRead.current++;
      setGatekeeper(after);
    } catch (e) {
      setPolicyError(String(e));
      await refreshPolicy();
    } finally { setBusy(null); }
  }

  const percent = progress?.total ? Math.round(100 * progress.downloaded / progress.total) : undefined;
  const progressText = progress && ({
    checking: t("正在检查安装条件…"), waiting: progress.message && t(progress.message),
    downloading: percent === undefined ? t("正在下载…") : t("已下载 {0}%", percent),
    verifying: t("正在验证版本和签名…"), installing: t("正在安装，请勿退出…"), finished: t("更新完成，正在重启…"),
  })[progress.phase];

  return (
    <>
      <div className="page-head"><div className="page-title">{t("关于与更新")}</div>
        <button type="button" className="link-btn" onClick={() => void api.openReleases(result?.available ? "v" + result.version : null).catch((e) => setError(String(e)))}>
          {t("发布记录")}<ExternalIcon />
        </button>
      </div>
      <section className="section panel update-panel">
        <div className="row app-info">
          <IsletMark />
          <div className="row-main">
            <div className="brand-name">Islet Pet</div>
            <div className="row-desc">{version ? t("当前版本 v{0}", version) : t("正在读取版本…")}</div>
          </div>
          <button type="button" className="btn primary" onClick={() => void apply(draft, true)} disabled={!!busy}>
            <RefreshIcon className={busy === "check" ? "spinning" : ""} />
            {busy === "check" ? t("检查中…") : draft ? t("保存并检查更新") : t("立即检查")}
          </button>
        </div>
        <div className="row" role="status">
          <div className="row-main">
            {result ? <>
              <div className="row-title result-note"><CheckIcon />{result.available
                ? t("发现新版本 v{0}", result.version) + (result.preview ? t(" 预览版") : "")
                : result.reason ? translateDiagnostic(t, result.reason) : t("当前已是最新版本")}</div>
              {result.available && result.reason && <div className="row-desc">{translateDiagnostic(t, result.reason)}</div>}
              {result.notes && <div className="row-desc update-notes">{result.notes}</div>}
            </> : <div className="row-desc">{deferred ? t("已推迟更新，随时可以重新检查。") : t("发现新版时只提醒。确认下载并安装后，应用会验证签名并重启。")}</div>}
          </div>
        </div>
        {result?.available && !progress && <div className="row row-actions">
          <button type="button" className="link-btn" disabled={!!busy} onClick={() => { clearResult(); setDeferred(true); }}>{t("稍后处理")}</button>
          {result.hasPkg && <button type="button" className="btn" disabled={!!busy} onClick={() => void api.openPkgDownload(result.id).catch((e) => setError(String(e)))}>{t("下载 PKG")}</button>}
          {result.installable && <button type="button" className="btn primary" onClick={() => void install()} disabled={!!busy || !!draft}>{t("下载并安装")}</button>}
        </div>}
        {progress && <div className="row" role="status">
          <div className="row-main">{progressText}{progress.phase === "downloading" && <progress max={100} value={percent} />}</div>
          {!["installing", "finished"].includes(progress.phase) && <button type="button" className="btn" onClick={() => void api.cancelUpdate(progress.id).catch((e) => setError(String(e)))}>{t("取消更新")}</button>}
        </div>}
        {error && <div role="alert" className="row result-note error"><AlertIcon /><span className="row-main">{translateDiagnostic(t, error)}</span></div>}
      </section>

      <section className="section">
        <div className="section-label">{t("更新偏好")}</div>
        <div className="panel">
          <div className="row">
            <div className="row-main"><div className="row-title">{t("自动检查更新")}</div><div className="row-desc">{t("每次启动后检查，之后每 24 小时一次。关闭后仍可手动检查。")}</div></div>
            <button type="button" className={autoCheck ? "toggle on" : "toggle"} role="switch" aria-label={t("自动检查更新")} aria-checked={autoCheck} disabled={!!busy} onClick={() => void apply(null, false, { autoUpdateCheck: !autoCheck })} />
          </div>
          <div className="row">
            <div className="row-main"><label className="row-title" htmlFor="update-channel">{t("更新频道")}</label><div className="row-desc">{t("预览版频道也会收到更新的稳定版。")}</div></div>
            <select id="update-channel" value={channel} disabled={!!busy} onChange={(event) => void apply(null, false, { updateChannel: event.target.value as UpdateChannel })}>
              <option value="stable">{t("稳定版")}</option>
              <option value="preview">{t("预览版")}</option>
            </select>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="section-label">{t("更新代理")}</div>
        <div className="panel">
          <div className="row">
            <div className="row-main">
              <label className="row-title" htmlFor="update-proxy">{t("连接方式")}</label>
              <div className="row-desc">{t("检查和应用内下载都使用这里的设置。默认跟随系统。")}</div>
            </div>
            <select id="update-proxy" value={current.mode} disabled={!!busy}
              onChange={(e) => changeMode(e.target.value as UpdateProxy["mode"])}>
              <option value="system">{t("跟随系统")}</option>
              <option value="manual">{t("手动代理")}</option>
              <option value="direct">{t("关闭代理（直连）")}</option>
            </select>
          </div>
          {current.mode === "manual" && <form className="row proxy-form" onSubmit={(e) => {
            e.preventDefault();
            if (draft) void apply(draft, false);
          }}>
            <label className="row-title" htmlFor="proxy-address">{t("代理地址")}</label>
            <input id="proxy-address" type="text" autoComplete="off" spellCheck={false} disabled={!!busy}
              aria-describedby="proxy-help" placeholder="http://127.0.0.1:7897" value={current.address}
              onChange={(e) => edit({ mode: "manual", address: e.target.value })} />
            <button className="btn" type="submit" disabled={!!busy || !draft}>{t("保存")}</button>
            <div className="row-desc" id="proxy-help">{t("支持 HTTP、HTTPS、SOCKS5 和 SOCKS5H。请填写主机和端口，不含账号密码。")}</div>
          </form>}
        </div>
      </section>

      {saved && <div className="result-note" role="status"><CheckIcon />{t("代理设置已保存")}</div>}
      {gatekeeper?.supported && <section className="section">
        <div className="section-label">{t("首次打开与系统安全")}</div>
        <div className="panel security-panel">
          <div className="row">
            <ShieldIcon />
            <div className="row-main">
              <div className="row-title">{t(gatekeeper.message)}</div>
              <div className="row-desc">{t("应用和 PKG 未经 Apple 公证。首次打开受阻时，建议只为当前文件选择「仍要打开」，按系统提示认证。")}</div>
            </div>
            <button type="button" className="btn" onClick={() => void api.openSecuritySettings().catch((e) => setPolicyError(String(e)))}>{t("隐私与安全性")}<ExternalIcon /></button>
          </div>
          <details className="security-details" onToggle={(e) => { if (!e.currentTarget.open) setConfirmPolicy(null); }}>
            <summary>{t("高级选项 · 整台 Mac 的应用来源")}</summary>
            <div className="row-desc">{t("允许所有来源会降低对其他下载应用的保护。新版 macOS 还需在系统设置中手动选择「任何来源」。完成后请恢复 Gatekeeper。")}</div>
            <div className="row-actions">
              <button type="button" className="link-btn" disabled={!!busy} onClick={() => { setPolicyError(""); setConfirmPolicy(null); void refreshPolicy(); }}>{t("刷新状态")}</button>
              {confirmPolicy === null ? <button type="button" className="btn" disabled={!!busy || gatekeeper.enabled === null}
                onClick={() => setConfirmPolicy(gatekeeper.enabled)}>{gatekeeper.enabled === false ? t("恢复 Gatekeeper") : t("允许所有来源")}</button> : <>
                <span className="row-desc">{confirmPolicy ? t("确认对整台 Mac 放宽保护？") : t("确认重新启用 Gatekeeper？")}</span>
                <button type="button" className="btn" onClick={() => setConfirmPolicy(null)}>{t("取消")}</button>
                <button type="button" className="btn" onClick={() => void toggleGatekeeper(confirmPolicy)}>{t("确认并请求管理员认证")}</button>
              </>}
            </div>
          </details>
          {policyError && <div role="alert" className="row result-note error">{translateDiagnostic(t, policyError)}</div>}
        </div>
      </section>}
    </>
  );
}
