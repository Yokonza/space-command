import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./shared/theme.css";
import { AppProvider } from "./shared/store";
import App from "./main/App";
import { ready } from "./lang";

ready.then(() => createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <AppProvider>
      <App />
    </AppProvider>
  </StrictMode>,
));
