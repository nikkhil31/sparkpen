import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { api } from "./lib/api";
import "@fontsource-variable/space-grotesk";
import "./app.css";

// Uncaught errors go to Rust, which scrubs them and only ever sends them if the user opted in.
window.addEventListener("error", (e) => {
  void api.reportFrontendError("error", e.error?.name ?? "Error", e.error?.stack ?? "");
});
window.addEventListener("unhandledrejection", (e) => {
  const r = e.reason as { name?: string; stack?: string } | undefined;
  void api.reportFrontendError("unhandledrejection", r?.name ?? "Error", r?.stack ?? "");
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
