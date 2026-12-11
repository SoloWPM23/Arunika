// Titik masuk frontend yang menampilkan splash atau aplikasi utama sesuai label jendela.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "@fontsource-variable/inter";
import "./styles/tokens.css";
import "./styles/global.css";
import "./i18n";
import { App } from "./app";
import { ShutdownGuard } from "./features/shutdown/shutdownGuard";
import { SplashScreen } from "./features/splash/splashScreen";

// Jendela splash dan jendela utama memuat bundle yang sama; label jendela menentukan isinya.
const isSplash = getCurrentWindow().label === "splash";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isSplash ? (
      <SplashScreen />
    ) : (
      <ShutdownGuard>
        <App />
      </ShutdownGuard>
    )}
  </StrictMode>,
);
