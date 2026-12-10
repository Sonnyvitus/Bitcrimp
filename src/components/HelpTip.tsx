import { useId, useState } from "react";
import { HelpCircle } from "lucide-react";
import { useI18n } from "../lib/i18n";

interface HelpTipProps {
  label: string;
  text: string;
}

export function HelpTip({ label, text }: HelpTipProps) {
  const { pick } = useI18n();
  const id = useId();
  const [expanded, setExpanded] = useState(false);

  return (
    <span className="inline-flex items-center">
      <button
        type="button"
        className="mp-helptip-btn"
        aria-label={pick(`Hilfe zu ${label}`, `Help for ${label}`)}
        aria-expanded={expanded}
        {...({
          interestfor: id,
          popovertarget: id,
          popovertargetaction: "show",
        } as Record<string, string>)}
      >
        <HelpCircle className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      <div
        id={id}
        role="tooltip"
        className="mp-tooltip"
        {...({ popover: "hint" } as Record<string, string>)}
        onToggle={(e) => {
          const ev = e.nativeEvent as ToggleEvent;
          setExpanded(ev.newState === "open");
        }}
      >
        {text}
      </div>
    </span>
  );
}
