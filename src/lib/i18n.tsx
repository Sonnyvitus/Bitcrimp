import { createContext, useContext, useEffect, useMemo } from "react";
import type { AppLanguage } from "../types/bitcrimp";

interface I18nContextValue {
  lang: AppLanguage;
  isEn: boolean;
  locale: string;
  pick: <T>(de: T, en: T) => T;
}

const I18nContext = createContext<I18nContextValue>({
  lang: "de",
  isEn: false,
  locale: "de-DE",
  pick: (de) => de,
});

export function I18nProvider({
  language,
  children,
}: {
  language: AppLanguage;
  children: React.ReactNode;
}) {
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  const value = useMemo<I18nContextValue>(
    () => ({
      lang: language,
      isEn: language === "en",
      locale: language === "en" ? "en-US" : "de-DE",
      pick: (de, en) => (language === "en" ? en : de),
    }),
    [language]
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}
