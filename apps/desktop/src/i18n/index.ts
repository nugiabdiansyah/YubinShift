import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import { en } from "./en";

// Key datar (titik bukan pemisah) dan parameter `{nama}` seperti di docs/ui/desktop-v1.md §6.
void i18n.use(initReactI18next).init({
  // Teks dari `en`; kode `en-GB` hanya memilih urutan tanggal hari-bulan seperti contoh di spesifikasi (`12 Mar 2024`).
  lng: "en-GB",
  fallbackLng: "en",
  resources: { en: { translation: en } },
  keySeparator: false,
  nsSeparator: false,
  returnNull: false,
  interpolation: { prefix: "{", suffix: "}", escapeValue: false },
  react: { useSuspense: false },
});

export default i18n;
