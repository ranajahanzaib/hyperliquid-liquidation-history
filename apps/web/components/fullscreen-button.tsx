"use client";

import { Maximize2, Minimize2 } from "lucide-react";
import { useEffect, useState } from "react";

export function FullscreenButton() {
  const [active, setActive] = useState(false);
  useEffect(() => {
    const update = () => setActive(Boolean(document.fullscreenElement));
    document.addEventListener("fullscreenchange", update);
    return () => document.removeEventListener("fullscreenchange", update);
  }, []);
  return <button className="chartFullscreenButton" type="button" onClick={async (event) => {
    const panel = event.currentTarget.closest(".panel, .featurePanel");
    if (document.fullscreenElement) await document.exitFullscreen();
    else if (panel?.requestFullscreen) await panel.requestFullscreen();
  }} aria-label={active ? "Exit fullscreen chart" : "View chart fullscreen"} title={active ? "Exit fullscreen" : "View fullscreen"}>
    {active ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
  </button>;
}
