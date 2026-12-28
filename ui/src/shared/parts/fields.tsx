import { useId, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Icon, hoverable } from "../icons";
import { invoke } from "../api";
import { cx } from "./cx";
import { Button } from "./buttons";
import { Tip } from "./sheets";
import { useToast } from "./toasts";
import { t } from "../../lang";

/* Text field ------------------------------------------------------------- */

export function Field({ label, value, onChange, secret, help, placeholder, optional, error, multiline, onEnter, autoFocus, hideLabel }: { label: string; value: string; onChange: (v: string) => void; secret?: boolean; help?: string; placeholder?: string; optional?: boolean; error?: string; multiline?: boolean; onEnter?: () => void; autoFocus?: boolean; hideLabel?: boolean }) {
  const id = useId();
  const [show, setShow] = useState(false);
  const Tag = multiline ? "textarea" : "input";
  return (
    <div className={cx("field", error && "bad")}>
      <label htmlFor={id} className={cx("field-l", hideLabel && "sr")}>
        {label}
        {optional && <span className="field-opt">{t("Optional")}</span>}
      </label>
      <div className="field-box">
        <Tag
          id={id}
          className="field-in"
          type={secret && !show ? "password" : "text"}
          value={value}
          placeholder={placeholder}
          autoFocus={autoFocus}
          spellCheck={!secret}
          autoComplete="off"
          aria-describedby={help || error ? `${id}-h` : undefined}
          aria-invalid={!!error || undefined}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && onEnter) {
              e.preventDefault();
              onEnter();
            }
          }}
          rows={multiline ? 3 : undefined}
        />
        {secret && (
          <Tip text={show ? t("Hide") : t("Show")}>
            <Button kind="ghost" size="sm" icon={show ? "eyeOff" : "eye"} aria-label={show ? t("Hide key") : t("Show key")} onClick={() => setShow((s) => !s)} />
          </Tip>
        )}
      </div>
      <AnimatePresence initial={false}>
        {(error || help) && (
          <motion.p key={error ?? "h"} id={`${id}-h`} className={cx("field-h", error && "err")} initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }}>
            {error ?? help}
          </motion.p>
        )}
      </AnimatePresence>
    </div>
  );
}

/* Search ------------------------------------------------------------------ */

export function Search({ value, onChange, label = t("Search"), placeholder = "Search" }: { value: string; onChange: (v: string) => void; label?: string; placeholder?: string }) {
  const ref = useRef<HTMLInputElement>(null);
  return (
    <motion.label className="search" {...hoverable}>
      <Icon name="search" size={16} />
      <input
        ref={ref}
        type="search"
        aria-label={label}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && value) {
            e.stopPropagation();
            onChange("");
          }
        }}
      />
      <AnimatePresence>
        {value && (
          <motion.button
            className="search-x"
            aria-label={t("Clear search")}
            initial={{ opacity: 0, scale: 0.6 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.6 }}
            onClick={() => {
              onChange("");
              ref.current?.focus();
            }}
          >
            <Icon name="close" size={12} />
          </motion.button>
        )}
      </AnimatePresence>
    </motion.label>
  );
}

/* Browse ----------------------------------------------------------------- */

/** Windows' own folder picker, starting at `start`; `onPick` gets the folder chosen. A path box stays beside it
 *  for the keyboard. */
export function Browse({ start, onPick, label = t("Browse") }: { start?: string | null; onPick: (folder: string) => void; label?: string }) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const pick = () => {
    setBusy(true);
    invoke("pick_folder", { start: start || null })
      .then((f) => f && onPick(f), (e) => toast((e as Error).message, "error"))
      .finally(() => setBusy(false));
  };
  return (
    <Button size="sm" icon="folder" busy={busy} onClick={pick}>
      {label}
    </Button>
  );
}
