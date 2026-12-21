import type { Translator } from "../lib/i18n";
import { translateDiagnostic } from "../lib/i18n";
import { useTranslation } from "../lib/useLocalization";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import {
  FIRMWARE_ACTION_LABEL,
  firmwareDetails,
  type FirmwareAction,
  type FirmwareStatus,
} from "../lib/deviceFirmware";
import type {
  DeviceDiscoveryView,
  DeviceLinkState,
  DeviceLinkView,
} from "../lib/types";
import { AlertIcon, InfoIcon, RefreshIcon, ShieldIcon } from "../components/Icons";

const LINK_TITLE: Record<DeviceLinkState, string> = {
  disconnected: "未连接",
  connecting: "正在连接",
  awaitingPairing: "等待系统配对",
  connected: "已连接",
  error: "连接未建立",
};

function deviceLabel(name: string | null, t: Translator): string {
  return name?.trim() ? name : t("未命名设备");
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function linkDescription(link: DeviceLinkView | null, t: Translator): string {
  if (!link || link.state === "disconnected") {
    return t("首次连接请先在板端进入配对，再扫描、选择并连接设备。");
  }
  const name = deviceLabel(link.deviceName, t);
  switch (link.state) {
    case "connecting":
      return t("正在连接「{0}」并检查协议服务特征。", name);
    case "awaitingPairing":
      return t("请在系统配对提示中输入板端显示的 6 位配对码。完成受保护的状态订阅前不会同步数据。");
    case "connected":
      return t("已连接「{0}」，协议服务和受保护的状态订阅已建立。", name);
    case "error":
      return link.error ? translateDiagnostic(t, link.error) : t("连接未建立，请重新扫描后再试。");
  }
}

export function DeviceSettings() {
  const { t } = useTranslation();
  const [trust, setTrust] = useState<{ saved: boolean; confirmation: string | null } | null>(null);
  useEffect(() => {
    let active = true;
    const read = () => void api.companionTrust().then((value) => { if (active) setTrust(value); }).catch(() => undefined);
    read();
    const timer = window.setInterval(read, 500);
    return () => { active = false; window.clearInterval(timer); };
  }, []);
  const [discovery, setDiscovery] = useState<DeviceDiscoveryView | null>(null);
  const [link, setLink] = useState<DeviceLinkView | null>(null);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [pollError, setPollError] = useState<string | null>(null);
  const [firmware, setFirmware] = useState<FirmwareStatus | null>(null);
  const [firmwareError, setFirmwareError] = useState<string | null>(null);
  const [firmwareReadError, setFirmwareReadError] = useState<string | null>(null);
  const [firmwareBusy, setFirmwareBusy] = useState(false);
  const firmwareRequest = useRef(0);
  const firmwareReadPending = useRef(false);
  const firmwareActionPending = useRef(false);

  const refreshFirmware = useCallback(async () => {
    if (firmwareActionPending.current || firmwareReadPending.current) return;
    firmwareReadPending.current = true;
    const request = ++firmwareRequest.current;
    try {
      const next = await api.deviceFirmwareStatus();
      if (request === firmwareRequest.current) {
        setFirmware(next);
        setFirmwareReadError(null);
      }
    } catch (error) {
      if (request === firmwareRequest.current) {
        setFirmwareReadError(errorText(error));
      }
    } finally {
      firmwareReadPending.current = false;
    }
  }, []);

  useEffect(() => {
    void refreshFirmware();
    const timer = window.setInterval(() => void refreshFirmware(), 500);
    return () => {
      ++firmwareRequest.current;
      window.clearInterval(timer);
    };
  }, [refreshFirmware]);

  const runFirmwareAction = async (action: FirmwareAction) => {
    if (firmwareActionPending.current) return;
    firmwareActionPending.current = true;
    const request = ++firmwareRequest.current;
    setFirmwareBusy(true);
    setFirmwareError(null);
    try {
      const next = await api.deviceFirmwareAction(action);
      if (request === firmwareRequest.current) {
        setFirmware(next);
        setFirmwareReadError(null);
      }
    } catch (error) {
      if (request === firmwareRequest.current) setFirmwareError(errorText(error));
    } finally {
      firmwareActionPending.current = false;
      if (request === firmwareRequest.current) setFirmwareBusy(false);
    }
  };

  const refresh = useCallback(async () => {
    try {
      const [nextDiscovery, nextLink] = await Promise.all([
        api.deviceDiscovery(),
        api.deviceLink(),
      ]);
      setDiscovery(nextDiscovery);
      setLink(nextLink);
      setPollError(null);
    } catch (error) {
      setPollError(errorText(error));
    }
  }, []);

  useEffect(() => {
    let alive = true;
    const poll = async () => {
      try {
        const [nextDiscovery, nextLink] = await Promise.all([
          api.deviceDiscovery(),
          api.deviceLink(),
        ]);
        if (!alive) return;
        setDiscovery(nextDiscovery);
        setLink(nextLink);
        setPollError(null);
      } catch (error) {
        if (alive) setPollError(errorText(error));
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 500);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const act = useCallback(
    async (action: () => Promise<unknown>) => {
      setBusy(true);
      setActionError(null);
      try {
        await action();
        await refresh();
      } catch (error) {
        setActionError(errorText(error));
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const scanning = discovery?.scanning ?? false;
  const bannerError = actionError === discovery?.error ? pollError : actionError ?? pollError;
  const selected = discovery?.selectedDevice ?? null;
  const devices = discovery?.devices ?? [];
  const linkActive =
    link?.state === "connecting" ||
    link?.state === "awaitingPairing" ||
    link?.state === "connected";
  const canConnect = !busy && scanning && selected !== null && !linkActive;
  const firmwareView = firmware && firmwareDetails(firmware, t);
  const disconnectLabel =
    link?.state === "connected"
      ? t("断开连接")
      : link?.state === "error"
        ? t("清除错误")
        : t("取消连接");

  return (
    <>
      <div className="page-head">
        <div>
          <div className="page-title">{t("设备连接")}</div>
          <div className="page-sub">
            {t("通过蓝牙同步桌宠与待办。首次连接需要完成系统配对和设备确认。")}</div>
        </div>
        <div className="page-actions">
          <button
            type="button"
            className="btn"
            onClick={() => { void refresh(); void refreshFirmware(); }}
            disabled={busy}
          >
            <RefreshIcon /> {t("刷新状态")}</button>
        </div>
      </div>

      {bannerError && (
        <div className="notice device-warning" role="alert">
          <AlertIcon />
          <div>{actionError === bannerError ? translateDiagnostic(t, bannerError) : t("读取设备状态失败：{0}", translateDiagnostic(t, bannerError))}</div>
        </div>
      )}

      <div className="section" style={{ marginTop: 18 }}>
        <div className="section-label">{t("当前连接")}</div>
        <div className="panel">
          <div className="row">
            <div className="row-main">
              <div className="row-title">
                {trust?.confirmation ? t("等待设备确认") : t(LINK_TITLE[link?.state ?? "disconnected"])}
                {link?.deviceId && link.state !== "disconnected"
                  ? ` · ${deviceLabel(link.deviceName, t)}`
                  : ""}
              </div>
              <div className="row-desc">{trust?.confirmation ? t("请分别在板端和电脑上核对确认码。") : linkDescription(link, t)}</div>
            </div>
            {link && link.state !== "disconnected" && (
              <button
                type="button"
                className="btn"
                disabled={busy}
                onClick={() => void act(() => api.disconnectDevice())}
              >
                {disconnectLabel}
              </button>
            )}
          </div>
          {trust?.confirmation && (
            <div className="row">
              <div className="row-main">
                <div className="row-title">{t("设备确认码：{0}", trust.confirmation)}</div>
                <div className="row-desc">{t("与板上显示的号码核对，在两端确认。")}</div>
              </div>
              <button type="button" className="btn" disabled={busy}
                onClick={() => void act(() => api.confirmCompanion(trust.confirmation!))}>{t("号码一致")}</button>
            </div>
          )}
          {trust?.saved && (
            <div className="row">
              <div className="row-main">
                <div className="row-title">{t("已保存设备信任")}</div>
                <div className="row-desc">{t("蓝牙中断后会自动重连。主动断开后，可重新扫描并连接。")}</div>
              </div>
              <button type="button" className="btn" disabled={busy}
                onClick={() => void act(() => api.forgetCompanion())}>{t("解除信任")}</button>
            </div>
          )}
          {link?.state === "connected" && (
            <div className="row device-confirmed">
              <ShieldIcon />
              <div className="row-desc" style={{ marginTop: 0 }}>
                {trust?.saved ? t("已建立可信伴侣连接。") : t("基础连接已建立。同步宠物和待办需要新版伴侣固件。")}
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="section">
        <div className="section-label">{t("附近的 Islet Pet")}</div>
        <div className="panel">
          <div className="row">
            <div className="row-main">
              <div className="row-title">{t("蓝牙扫描")}</div>
              <div className="row-desc">
                {scanning
                  ? t("正在接收广播。设备若超过 10 秒没有再次广播，会从列表中移除。")
                  : t("查找附近的 Islet Pet 设备，以便手动选择连接。")}
              </div>
            </div>
            <button
              type="button"
              className="btn primary"
              disabled={busy || scanning || linkActive}
              onClick={() => void act(() => api.startDeviceDiscovery())}
            >
              {scanning ? t("正在扫描…") : t("开始扫描")}
            </button>
            {scanning && (
              <button
                type="button"
                className="btn"
                disabled={busy}
                onClick={() => void act(() => api.stopDeviceDiscovery())}
              >
                {t("停止并清空")}</button>
            )}
          </div>
          {discovery?.error && (
            <div className="row">
              <div className="row-desc device-error" role="alert" style={{ marginTop: 0 }}>
                {translateDiagnostic(t, discovery.error)}
              </div>
            </div>
          )}
          {devices.map((device) => {
            const isSelected = selected?.id === device.id;
            return (
              <div
                key={device.id}
                className={`row device-row ${isSelected ? "selected" : ""}`}
              >
                <div className="row-main">
                  <div className="row-title">{deviceLabel(device.name, t)}</div>
                  <div className="row-desc">
                    {device.rssi === null
                      ? t("信号强度未知")
                      : t("信号 {0} dBm", device.rssi)}
                    <span className="device-id" title={device.id}>
                      {" "}
                      · {device.id}
                    </span>
                  </div>
                </div>
                <span className="device-unverified">
                  {device.verified ? t("已验证") : t("未验证")}
                </span>
                <button
                  type="button"
                  className={`btn ${isSelected ? "primary" : ""}`}
                  disabled={busy || linkActive}
                  onClick={() => void act(() => api.selectDiscoveredDevice(device.id))}
                >
                  {isSelected ? t("已选择") : t("选择")}
                </button>
              </div>
            );
          })}
          {scanning && devices.length === 0 && (
            <div className="row">
              <div className="row-desc" style={{ marginTop: 0 }}>
                {t("正在查找设备… 请确认板端已上电，且距离电脑不要太远。")}</div>
            </div>
          )}
          {!scanning && devices.length === 0 && (
            <div className="row">
              <div className="row-desc" style={{ marginTop: 0 }}>
                {t("当前没有发现列表。点击“开始扫描”查找附近的设备。")}</div>
            </div>
          )}
        </div>
      </div>

      {selected && (
        <div className="section">
          <div className="section-label">{t("已选择")}</div>
          <div className="panel">
            <div className="row">
              <div className="row-main">
                <div className="row-title">{deviceLabel(selected.name, t)}</div>
                <div className="row-desc">
                  {t("仅凭广播和名称选择，尚未验证。连接后系统可能弹出配对提示。")}</div>
              </div>
              <button
                type="button"
                className="btn primary"
                disabled={!canConnect}
                onClick={() => void act(() => api.connectSelectedDevice())}
              >
                {t("连接此设备")}</button>
            </div>
          </div>
        </div>
      )}

      <div className="section">
        <div className="section-label">{t("设备固件 · 离线模拟")}</div>
        <div className="panel">
          <div className="row">
            <div className="row-main">
              <div className="row-title">{t("离线模拟，不会写入设备或执行真实刷写")}</div>
              <div className="row-desc">{t("无需连接蓝牙。实际设备首次迁移需通过 USB。")}</div>
            </div>
          </div>
          {firmware && firmwareView && (
            <div className="row" style={{ flexWrap: "wrap" }}>
              <div className="row-main">
                <div className="row-title">{firmwareView.title}</div>
                <div className="row-desc">{firmwareView.version}</div>
                {firmware.reason && <div className="row-desc">{t(firmware.reason)}</div>}
              </div>
              {firmware.actions.map((action) => (
                <button
                  key={action}
                  type="button"
                  className={action === "start" || action === "activate" ? "btn primary" : "btn"}
                  disabled={firmwareBusy}
                  onClick={() => void runFirmwareAction(action)}
                >
                  {t(FIRMWARE_ACTION_LABEL[action])}
                </button>
              ))}
            </div>
          )}
          {(firmwareError ?? firmwareReadError) && (
            <div className="row device-error" role="alert">{firmwareError ? translateDiagnostic(t, firmwareError) : t("读取固件模拟状态失败：{0}", translateDiagnostic(t, firmwareReadError!))}</div>
          )}
        </div>
      </div>

      <div className="section">
        <div className="notice">
          <InfoIcon />
          <div>
            {t("后续连接会核对设备身份。更换电脑或重装后，可在两端解除原有信任，再重新核对设备确认码。")}</div>
        </div>
      </div>
    </>
  );
}
