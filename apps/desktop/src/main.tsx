import React from "react";
import { createRoot } from "react-dom/client";
import "./theme.css";
import { startBoardRenderer } from "./lib/boardRenderer";
import { Island } from "./windows/Island";
import { Pet } from "./windows/Pet";
import { Settings } from "./windows/Settings";

const params = new URLSearchParams(window.location.search);
const view = params.get("view") ?? "island";
const Root = view === "pet" ? Pet : view === "settings" ? Settings : Island;

const container = document.getElementById("root");
if (view === "board-renderer") startBoardRenderer();
else if (container) {
  createRoot(container).render(
    <React.StrictMode>
      <Root />
    </React.StrictMode>,
  );
}
