import { useState } from "react";
import { api } from "../lib/api";
import type { SettingsPatch, UpdateInfo, UpdateProxy } from "../lib/types";
import { AlertIcon, CheckIcon, ExternalIcon, IsletMark, RefreshIcon } from "../components/Icons";

interface Props {
  version?: string;
  proxy: UpdateProxy;
  save: (patch: SettingsPatch) => Promise<void>;
}

export function UpdateSettings({ version, proxy, save }: Props) {
  const [draft, setDraft] = useState<UpdateProxy | null>(null);
  const [busy, setBusy] = useState<"save" | "check" | null>(null);
  const [result, setResult] = useState<UpdateInfo | null>(null);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const current = draft ?? proxy;

  function edit(next: UpdateProxy) {
    setDraft(next);
    setSaved(false);
    setError("");
    setResult(null);
  }

  // The check command deliberately reads only committed preferences. Never fall back
  // to a previous proxy when the user has edited an address and saving failed.
  async function apply(next: UpdateProxy | null, check: boolean) {
    if (busy) return;
    setBusy(check ? "check" : "save");
    setSaved(false);
    setResult(null);
    setError("");
    try {
      if (next) {
        await save({ updateProxy: next.mode === "manual" ? { mode: "manual", address: next.address.trim() } : next });
        setDraft(null);
        setSaved(!check);
      }
      if (check) setResult(await api.checkForUpdates());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  function changeMode(mode: UpdateProxy["mode"]) {
    if (mode === "manual") {
      edit(proxy.mode === "manual" ? proxy : { mode, address: "" });
    } else {
      edit({ mode });
      void apply({ mode }, false);
    }
  }

  function open(tag?: string) {
    setError("");
    void api.openReleases(tag).catch((e) => setError(String(e)));
  }

  return (
    <>
      <div className="page-head"><div className="page-title">关于</div></div>
      <section className="section panel">
        <div className="row app-info">
          <IsletMark />
          <div className="row-main">
            <div className="brand-name">Islet Pet</div>
            <div className="row-desc">{version ? '当前版本 v' + version : '正在读取版本…'}</div>
          </div>
          <button type="button" className="btn primary" onClick={() => void apply(draft, true)} disabled={!!busy}>
            <RefreshIcon className={busy === "check" ? "spinning" : ""} />
            {busy === "check" ? "检查中…" : draft ? "保存并检查更新" : "检查更新"}
          </button>
        </div>
        <div className="row">
          <div className="row-main" role="status">
            {result ? <div className="row-title result-note">
              <CheckIcon /> {result.available ? '发现新版本 v' + result.version + (result.preview ? ' 预览版' : '') : '当前已是最新版本'}
            </div> : <div className="row-desc">手动检查 GitHub 上的正式版和预览版，下载和安装由你决定。</div>}
          </div>
          <button type="button" className="link-btn" onClick={() => open(result?.available ? 'v' + result.version : undefined)}>
            {result?.available ? "前往下载" : "发布记录"} <ExternalIcon />
          </button>
        </div>
      </section>
      <section className="section">
        <div className="section-label">更新代理</div>
        <div className="panel">
          <div className="row">
            <div className="row-main">
              <label className="row-title" htmlFor="update-proxy">连接方式</label>
              <div className="row-desc">只影响检查更新。浏览器下载使用自己的网络设置。</div>
            </div>
            <select id="update-proxy" value={current.mode} disabled={!!busy}
              onChange={(e) => changeMode(e.target.value as UpdateProxy["mode"])}>
              <option value="system">跟随系统</option>
              <option value="manual">手动代理</option>
              <option value="direct">关闭代理（直连）</option>
            </select>
          </div>
          {current.mode === "manual" && <form className="row proxy-form" onSubmit={(e) => {
            e.preventDefault();
            if (draft) void apply(draft, false);
          }}>
            <label className="row-title" htmlFor="proxy-address">代理地址</label>
            <input id="proxy-address" type="text" autoComplete="off" spellCheck={false} disabled={!!busy}
              aria-describedby="proxy-help" placeholder="http://127.0.0.1:7897" value={current.address}
              onChange={(e) => edit({ mode: "manual", address: e.target.value })} />
            <button className="btn" type="submit" disabled={!!busy || !draft}>保存</button>
            <div className="row-desc" id="proxy-help">支持 HTTP、HTTPS、SOCKS5 和 SOCKS5H。请填写主机和端口，不含账号密码。</div>
          </form>}
        </div>
        <div role="status" aria-live="polite">
          {error ? <div className="result-note error"><AlertIcon />{error}</div>
            : saved && <div className="result-note"><CheckIcon />代理设置已保存</div>}
        </div>
      </section>
    </>
  );
}
