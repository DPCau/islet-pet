import { useTranslation } from "../lib/useLocalization";
import type { Appearance } from "../lib/types";
import { CheckIcon } from "../components/Icons";

const options = [
  ["auto", "自动"],
  ["light", "浅色"],
  ["dark", "深色"],
] as const;

function Preview({ dark }: { dark: boolean }) {
  return (
    <span className={dark ? "preview night" : "preview"}>
      <svg viewBox="0 0 190 74" preserveAspectRatio="none">
        <path d="M0 46Q50 14 99 36T190 11V74H0Z" />
        <path d="M0 54Q48 74 106 43T190 34V74H0Z" />
      </svg>
      <span className="preview-window"><i /><i /><i /></span>
    </span>
  );
}

export function AppearanceSettings({ value, onChange, disabled }: {
  value: Appearance;
  onChange: (value: Appearance) => void;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  return (
    <section className="section">
      <div className="section-label">{t("外观")}</div>
      <div className="appearance-options" role="group" aria-label={t("设置窗口外观")}>
        {options.map(([mode, label]) => (
          <button key={mode} type="button" className="appearance-option" disabled={disabled}
            aria-pressed={mode === value} onClick={() => onChange(mode)}>
            <span className={'appearance-art ' + mode} aria-hidden="true">
              <Preview dark={mode === "dark"} />
              {mode === "auto" && <Preview dark />}
            </span>
            <span className="appearance-label">{t(label)}{mode === "auto" && <small>{t("跟随系统")}</small>}
              {mode === value && <CheckIcon />}
            </span>
          </button>
        ))}
      </div>
    </section>
  );
}
