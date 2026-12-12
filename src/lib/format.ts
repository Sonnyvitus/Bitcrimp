import type {
  AppLanguage,
  HistoryStatus,
  QueueStatus,
  SchedulerState,
  SkipReason,
} from "../types/bitcrimp";

const GIB = 1024 * 1024 * 1024;
const MIB = 1024 * 1024;

function numberLocale(lang: AppLanguage): string {
  return lang === "en" ? "en-US" : "de-DE";
}

export function formatNumber(
  value: number,
  lang: AppLanguage = "de",
  options?: Intl.NumberFormatOptions
): string {
  return value.toLocaleString(numberLocale(lang), options);
}

export function formatGb(bytes: number, lang: AppLanguage = "de"): string {
  const gb = bytes / GIB;
  return `${gb.toLocaleString(numberLocale(lang), {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })} GB`;
}

export function formatGbPrecise(
  bytes: number,
  lang: AppLanguage = "de"
): string {
  const gb = bytes / GIB;
  return `${gb.toLocaleString(numberLocale(lang), {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })} GB`;
}

export function formatMb(bytes: number, lang: AppLanguage = "de"): string {
  const mb = bytes / MIB;
  return `${mb.toLocaleString(numberLocale(lang), {
    maximumFractionDigits: 0,
  })} MB`;
}

export function formatDurationHms(totalSecs: number): string {
  const safe = Math.max(0, Math.floor(totalSecs));
  const h = Math.floor(safe / 3600);
  const m = Math.floor((safe % 3600) / 60);
  const s = safe % 60;
  return [h, m, s].map((v) => String(v).padStart(2, "0")).join(":");
}

export function formatEta(
  secs: number | null,
  lang: AppLanguage = "de"
): string {
  if (secs === null || !Number.isFinite(secs) || secs < 0) return "—";
  const total = Math.max(0, Math.round(secs));
  if (total < 60) return `${total} s`;
  if (total < 3600) {
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${m} min ${String(s).padStart(2, "0")} s`;
  }
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  return lang === "en"
    ? `${h}h ${String(m).padStart(2, "0")}m`
    : `${h} Std. ${String(m).padStart(2, "0")} min`;
}

export function formatTimestamp(
  iso: string,
  lang: AppLanguage = "de"
): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(numberLocale(lang), {
    day: "2-digit",
    month: "2-digit",
    year: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatResolution(
  width: number | null,
  height: number | null
): string {
  if (!width || !height) return "—";
  if (width >= 3840 || height >= 2160) return `4K (${width}×${height})`;
  if (width >= 1920 || height >= 1080) return `1080p (${width}×${height})`;
  if (width >= 1280 || height >= 720) return `720p (${width}×${height})`;
  return `${width}×${height}`;
}

export function formatStepLabel(
  status: QueueStatus,
  lang: AppLanguage = "de"
): string {
  if (lang === "en") {
    switch (status) {
      case "pending":
        return "Queued";
      case "analyzing":
        return "Analyzing";
      case "staging":
        return "Staging";
      case "encoding":
        return "Encoding";
      case "verifying":
        return "Verifying";
      case "copyingBack":
        return "Saving";
      case "paused":
        return "Paused";
      case "completed":
        return "Completed";
      case "skipped":
        return "Skipped";
      case "failed":
        return "Failed";
    }
  }

  switch (status) {
    case "pending":
      return "Wartend";
    case "analyzing":
      return "Voranalyse";
    case "staging":
      return "Vorladen";
    case "encoding":
      return "Kodiere";
    case "verifying":
      return "Prüfe";
    case "copyingBack":
      return "Speichern";
    case "paused":
      return "Pausiert";
    case "completed":
      return "Fertig";
    case "skipped":
      return "Übersprungen";
    case "failed":
      return "Fehler";
  }
}

export function formatHistoryStatus(
  status: HistoryStatus,
  lang: AppLanguage = "de"
): string {
  if (lang === "en") {
    switch (status) {
      case "replaced":
        return "Replaced";
      case "dryRunSaved":
        return "Dry-Run";
      case "skipped":
        return "Skipped";
      case "failed":
        return "Failed";
    }
  }

  switch (status) {
    case "replaced":
      return "Ersetzt";
    case "dryRunSaved":
      return "Testmodus";
    case "skipped":
      return "Übersprungen";
    case "failed":
      return "Fehler";
  }
}

export function formatSkipReason(
  reason: SkipReason,
  lang: AppLanguage = "de"
): string {
  if (lang === "en") {
    switch (reason) {
      case "alreadyTargetCodec":
        return "Already AV1/HEVC";
      case "lowSavings":
        return "Low Savings";
      case "nameCollision":
        return "Name Collision";
      case "discStructure":
        return "VIDEO_TS / BDMV";
      case "manualSkip":
        return "Manually Skipped";
      case "verificationFailed":
        return "Verification Failed";
    }
  }

  switch (reason) {
    case "alreadyTargetCodec":
      return "Bereits AV1/HEVC";
    case "lowSavings":
      return "Geringe Ersparnis";
    case "nameCollision":
      return "Namenskollision";
    case "discStructure":
      return "VIDEO_TS / BDMV";
    case "manualSkip":
      return "Manuell übersprungen";
    case "verificationFailed":
      return "Prüfung fehlgeschlagen";
  }
}

export function formatSchedulerState(
  state: SchedulerState,
  lang: AppLanguage = "de"
): string {
  if (lang === "en") {
    switch (state) {
      case "idle":
        return "Idle";
      case "running":
        return "Running";
      case "paused":
        return "Paused";
      case "stoppingAfterCurrent":
        return "Stopping after job";
      case "shuttingDown":
        return "Shutting down...";
    }
  }

  switch (state) {
    case "idle":
      return "Bereit";
    case "running":
      return "Aktiv";
    case "paused":
      return "Pausiert";
    case "stoppingAfterCurrent":
      return "Stoppt nach Job";
    case "shuttingDown":
      return "Beendet...";
  }
}

function formatOneDecimal(value: number, lang: AppLanguage): string {
  return value.toLocaleString(numberLocale(lang), {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });
}

/**
 * Formatiert geschätzte/tatsächliche Platzersparnis für Laien sofort verständlich.
 * Negative Ersparnis bedeutet, dass die neue Datei größer wäre als das Original.
 */
export function formatPredictedSavings(
  pct: number | null,
  lang: AppLanguage = "de"
): string {
  if (pct === null || !Number.isFinite(pct)) return "—";
  if (pct < 0) {
    return lang === "en"
      ? `+${formatOneDecimal(Math.abs(pct), lang)}% larger`
      : `+${formatOneDecimal(Math.abs(pct), lang)} % größer`;
  }
  return lang === "en"
    ? `${formatOneDecimal(pct, lang)}% saved`
    : `${formatOneDecimal(pct, lang)} % gespart`;
}

/**
 * Wandelt `ab-av1`-Überspring-Meldungen (auch bereits in SQLite gespeicherte Alt-Texte)
 * in einen klaren Hinweistext in der aktiven Sprache um.
 */
export function formatStatusNote(
  raw: string | null,
  predictedSavingsPct?: number | null,
  lang: AppLanguage = "de"
): string | null {
  if (!raw) return null;
  const normalized = raw.trim().toLowerCase();
  const isInsufficientSavingsText =
    normalized.includes("failed to find a suitable crf") ||
    normalized.includes("kein geeigneter crf-wert gefunden") ||
    normalized.startsWith("kein fehler – video wurde zum schutz übersprungen") ||
    normalized.startsWith("not an error – video skipped to protect the original") ||
    normalized.startsWith("kein fehler – original nach kodierung geschützt") ||
    normalized.startsWith("not an error – original protected after encoding");

  if (!isInsufficientSavingsText) {
    return raw;
  }

  // Wenn bereits eine passend lokalisierte Meldung vorliegt, direkt beibehalten.
  if (
    lang === "de" &&
    (normalized.startsWith("kein fehler – video wurde zum schutz übersprungen") ||
      normalized.startsWith("kein fehler – original nach kodierung geschützt"))
  ) {
    return raw;
  }
  if (
    lang === "en" &&
    (normalized.startsWith("not an error – video skipped to protect the original") ||
      normalized.startsWith("not an error – original protected after encoding"))
  ) {
    return raw;
  }

  const hasPct =
    predictedSavingsPct !== null &&
    predictedSavingsPct !== undefined &&
    Number.isFinite(predictedSavingsPct);

  if (lang === "en") {
    if (hasPct) {
      if (predictedSavingsPct < 0) {
        return `Not an error – video skipped to protect the original: To keep your quality target, the new file would be approx. ${formatOneDecimal(Math.abs(predictedSavingsPct), "en")}% larger than the original. Original remains untouched.`;
      }
      return `Not an error – video skipped to protect the original: At full target quality, only approx. ${formatOneDecimal(predictedSavingsPct, "en")}% savings were predicted (below your minimum). Original remains untouched.`;
    }
    return "Not an error – video skipped to protect the original: Your quality target could not be met with enough space savings (typical for already heavily compressed SD videos). Original remains untouched.";
  }

  if (hasPct) {
    if (predictedSavingsPct < 0) {
      return `Kein Fehler – Video wurde zum Schutz übersprungen: Für das gewünschte Qualitätsziel wäre die neue Datei ca. ${formatOneDecimal(Math.abs(predictedSavingsPct), "de")} % größer als das Original. Original bleibt unverändert.`;
    }
    return `Kein Fehler – Video wurde zum Schutz übersprungen: Bei voller Zielqualität wären nur ca. ${formatOneDecimal(predictedSavingsPct, "de")} % Ersparnis möglich gewesen (unter deinem Minimum). Original bleibt unverändert.`;
  }
  return "Kein Fehler – Video wurde zum Schutz übersprungen: Das Qualitätsziel ließ sich nicht mit genug Platzersparnis erreichen (z. B. bei bereits stark komprimierten SD-Videos). Original bleibt unverändert.";
}

/**
 * Liefert eine kompakte 2–4-Wort-Kurzbegründung für übersprungene oder fehlgeschlagene
 * Verlaufseinträge, damit Nutzer auf einen Blick erkennen, was passiert ist.
 */
export function formatHistoryShortReason(
  status: HistoryStatus,
  errorLog: string | null,
  savingsPct: number | null,
  lang: AppLanguage = "de"
): string | null {
  if (status === "replaced" || status === "dryRunSaved") {
    return null;
  }

  const raw = errorLog?.trim() ?? "";
  const normalized = raw.toLowerCase();

  if (status === "skipped") {
    const codecMatch = raw.match(/codec (?:ist bereits|is already) '([^']+)'/i);
    if (codecMatch) {
      const codec = codecMatch[1].toUpperCase();
      return lang === "en" ? `Already ${codec}` : `Bereits ${codec}`;
    }

    if (
      normalized.includes("kleiner als 1 mb") ||
      normalized.includes("smaller than 1 mb")
    ) {
      return lang === "en" ? "Too small (< 1 MB)" : "Zu klein (< 1 MB)";
    }

    if (normalized.includes("manuell") || normalized.includes("manual")) {
      return lang === "en" ? "Manual" : "Manuell";
    }

    const isPostEncode =
      normalized.includes("nach kodierung geschützt") ||
      normalized.includes("protected after encoding");
    const isLarger =
      (savingsPct !== null && Number.isFinite(savingsPct) && savingsPct < 0) ||
      normalized.includes("größer") ||
      normalized.includes("larger");

    if (isPostEncode) {
      if (isLarger) {
        return lang === "en" ? "Would be larger" : "Wäre größer";
      }
      return lang === "en"
        ? "Below min. (post-encode)"
        : "Unter Minimum (nach Encode)";
    }

    if (isLarger) {
      return lang === "en" ? "Would be larger" : "Wäre größer";
    }

    const minMatch = raw.match(/minimum:\s*([0-9]+(?:[.,][0-9]+)?)\s*%/i);
    if (minMatch) {
      return lang === "en"
        ? `Below min. (< ${minMatch[1]}%)`
        : `Unter Minimum (< ${minMatch[1]} %)`;
    }

    if (
      (savingsPct !== null && Number.isFinite(savingsPct) && savingsPct >= 0) ||
      normalized.includes("suitable crf") ||
      normalized.includes("platzersparnis")
    ) {
      return lang === "en" ? "Below min. savings" : "Unter Minimum";
    }

    return null;
  }

  if (status === "failed") {
    if (
      normalized.includes("no such file or directory") ||
      normalized.includes("nicht gefunden")
    ) {
      return lang === "en"
        ? "File/drive not found"
        : "Datei/Laufwerk nicht gefunden";
    }
    if (
      normalized.includes("invalid data found") ||
      normalized.includes("moov atom not found")
    ) {
      return lang === "en" ? "Corrupt video file" : "Defekte Videodatei";
    }
    if (normalized.includes("exit code: 1073807364")) {
      return lang === "en"
        ? "Stopped by Windows restart"
        : "Durch Windows-Neustart beendet";
    }
    if (normalized.includes("non-monotonic dts")) {
      return lang === "en"
        ? "Audio timestamp error"
        : "Audio-Zeitstempel-Fehler";
    }
    if (normalized.includes("laufzeit-abweichung")) {
      return lang === "en" ? "Duration mismatch" : "Laufzeit-Abweichung";
    }
    if (normalized.includes("größenschutz")) {
      return lang === "en"
        ? "Size guard triggered"
        : "Größenschutz ausgelöst";
    }
  }

  return null;
}
