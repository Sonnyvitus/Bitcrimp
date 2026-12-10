import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { App } from "./App";

if (!("interestForElement" in HTMLButtonElement.prototype)) {
  void import("interestfor");
}

const hintProbe = document.createElement("div");
hintProbe.popover = "hint";
if (hintProbe.popover !== "hint") {
  document.addEventListener(
    "beforetoggle",
    (event) => {
      const target = event.target as HTMLElement | null;
      const toggleEvent = event as ToggleEvent;
      if (!target || toggleEvent.newState !== "open") return;
      const isToggletip =
        target.getAttribute("popover") === "hint" &&
        target.id &&
        document.querySelector(`[popovertarget="${CSS.escape(target.id)}"]`);
      if (isToggletip) {
        target.popover = "auto";
      }
    },
    true
  );
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <App />
  </StrictMode>
);
