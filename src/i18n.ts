// Terjemahan UI (SET-07, NFR-UX-01). Semua teks UI berasal dari file locales.
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en/common.json";
import id from "./locales/id/common.json";

export const resources = { en: { translation: en }, id: { translation: id } };

void i18n.use(initReactI18next).init({
  resources,
  lng: "en",
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

export default i18n;
