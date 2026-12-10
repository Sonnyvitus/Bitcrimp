import { ArrowRight, Info, Settings, ShieldCheck } from "lucide-react";
import { useI18n } from "../lib/i18n";
import type { AppSettings } from "../types/bitcrimp";

interface PipelineViewProps {
  settings: AppSettings;
  onOpenSettings: () => void;
}

export function PipelineView({ settings, onOpenSettings }: PipelineViewProps) {
  const { locale, pick } = useI18n();
  const metricLabel = settings.qualityMetric === "vmaf" ? "VMAF" : "XPSNR";
  const metricTarget =
    settings.qualityMetric === "vmaf"
      ? settings.vmafTarget.toLocaleString(locale, {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        })
      : settings.xpsnrTarget.toLocaleString(locale, {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        });
  const maxEncodedPct = Math.max(10, 100 - settings.minSavingsPercent);
  const codecLabel =
    settings.videoCodec === "av1"
      ? "AV1"
      : settings.videoCodec === "hevc"
        ? "HEVC"
        : "H.264";
  const bitLabel = settings.videoCodec === "h264" ? "8-Bit" : "10-Bit";
  const backendLabel =
    settings.encoderBackend === "auto"
      ? pick("Auto (NVENC → QSV → AMF → CPU)", "Auto (NVENC → QSV → AMF → CPU)")
      : settings.encoderBackend === "nvenc"
        ? "NVIDIA NVENC"
        : settings.encoderBackend === "qsv"
          ? "Intel QSV"
          : settings.encoderBackend === "amf"
            ? "AMD AMF"
            : "CPU (Software)";
  const profileLabel =
    settings.encoderProfile === "uhq"
      ? pick("24/7 Maximale Qualität (UHQ / Slow)", "24/7 Maximum Quality (UHQ / Slow)")
      : pick("Schnell / Ausgewogen (HQ / Medium)", "Fast / Balanced (HQ / Medium)");

  const audioLabel = (() => {
    if (settings.audioMode === "auto") {
      const surLabel =
        settings.smartAudioSurround === "copy"
          ? pick("5.1/7.1: 1:1 Kopie", "5.1/7.1: Copy 1:1")
          : pick("5.1/7.1: Opus 256k/320k", "5.1/7.1: Opus 256k/320k");
      return pick(
        `Smart Audio (Opus/kl. AAC Kopie · Mono 64k · Stereo 112k · ${surLabel})`,
        `Smart Audio (Copy Opus/small AAC · Mono 64k · Stereo 112k · ${surLabel})`
      );
    }
    if (settings.audioMode === "opus96") {
      return "Opus 96 kbps Stereo";
    }
    return pick("Passthrough (Original-Ton behalten)", "Passthrough (Keep Original Audio)");
  })();

  const hdrLabel = settings.preserveHdrMetadata
    ? pick("HDR10 / HLG / BT.2020 automatisch erhalten", "HDR10 / HLG / BT.2020 preserved automatically")
    : pick("HDR-Metadaten-Übergabe deaktiviert", "HDR metadata pass-through disabled");

  const langFilterLabel = (() => {
    const parts: string[] = [];
    if (settings.keepAudioLanguages.length > 0) {
      parts.push(
        pick(
          `Audio: ${settings.keepAudioLanguages.join(", ").toUpperCase()}`,
          `Audio: ${settings.keepAudioLanguages.join(", ").toUpperCase()}`
        )
      );
    }
    if (settings.keepSubtitleLanguages.length > 0) {
      parts.push(
        pick(
          `Untertitel: ${settings.keepSubtitleLanguages.join(", ").toUpperCase()}`,
          `Subtitles: ${settings.keepSubtitleLanguages.join(", ").toUpperCase()}`
        )
      );
    }
    return parts.length > 0 ? ` · ${parts.join(" · ")}` : "";
  })();

  const steps: {
    nr: number;
    title: string;
    summary: string;
    activeConfig: string;
  }[] = [
    {
      nr: 1,
      title: pick(
        "Schnell-Einreihen & Just-in-Time-Scan (ffprobe)",
        "Fast Queueing & Just-in-Time Scan (ffprobe)"
      ),
      summary: pick(
        "Beim Hinzufügen großer Ordner werden alle Videos in Sekunden ohne Wartezeit eingereiht. Erst direkt vor dem jeweiligen Transcode prüft ffprobe Auflösung, Codec, HDR und Tonspuren – und überspringt fertige Codecs automatisch.",
        "When adding large libraries, all videos are queued within seconds without delay. Right before each job starts, ffprobe inspects resolution, codec, HDR, and audio – skipping modern codecs automatically."
      ),
      activeConfig: pick(
        `Überspringt: ${settings.skipCodecs.join(", ").toUpperCase()} · Kein Massen-ffprobe beim Import`,
        `Skips: ${settings.skipCodecs.join(", ").toUpperCase()} · No bulk ffprobe on import`
      ),
    },
    {
      nr: 2,
      title: pick("Halbbild-Prüfung (idet)", "Interlace Check (idet)"),
      summary: pick(
        "Bei Videos unter 4K prüft ein kurzer Scan ca. 400 Bilder auf echtes Interlacing. Progressive Videos und 4K+ bleiben unberührt (schärfer & schneller).",
        "For videos below 4K, a quick 400-frame scan checks for real interlacing. Progressive videos and 4K+ stay untouched (sharper & faster)."
      ),
      activeConfig: pick(
        "bwdif nur bei echtem Interlacing (< 4K)",
        "bwdif only on real interlacing (< 4K)"
      ),
    },
    {
      nr: 3,
      title: pick("Laufwerksschutz & Vorladen", "Drive Guard & Staging"),
      summary: pick(
        "Immer nur ein Worker gleichzeitig liest vom Ziellaufwerk oder schreibt zurück (schont Festplatten & NAS). Die Quelldatei wird vorher atomar in die RAM-Disk geladen.",
        "Only one worker at a time reads from or writes back to the target drive (protects HDDs & NAS). Source files are staged atomically to the RAM disk first."
      ),
      activeConfig: pick(
        `RAM: ${settings.ramdiskPath} (Reserve ${settings.ramdiskReserveMb} MB) · Fallback: ${settings.ssdFallbackPath}`,
        `RAM: ${settings.ramdiskPath} (${settings.ramdiskReserveMb} MB reserve) · Fallback: ${settings.ssdFallbackPath}`
      ),
    },
    {
      nr: 4,
      title: pick("Stichproben-Suche (ab-av1)", "Sample Search (ab-av1)"),
      summary: pick(
        "Statt eines starren CQ-Werts testet ab-av1 kurze Ausschnitte über das Video und sucht per Zielsuche den sparsamsten CQ, der das Qualitätsziel noch hält.",
        "Instead of a fixed CQ value, ab-av1 samples short clips across the video and finds the smallest CQ that still meets your quality target."
      ),
      activeConfig: pick(
        `Ziel: ${metricLabel} ≥ ${metricTarget} · Abbruch unter ${settings.minSavingsPercent} % Ersparnis`,
        `Target: ${metricLabel} ≥ ${metricTarget} · Abort below ${settings.minSavingsPercent}% savings`
      ),
    },
    {
      nr: 5,
      title: pick(
        `${codecLabel}-Transcode (${backendLabel} · ${bitLabel})`,
        `${codecLabel} Transcode (${backendLabel} · ${bitLabel})`
      ),
      summary: pick(
        "Erst wenn die Stichprobe genug Ersparnis verspricht, kodiert der gewählte Hardware- oder CPU-Encoder das Video – inklusive Smart Audio und optionalem HDR-Farbraum-Erhalt bei 10-Bit.",
        "Only after sample search confirms sufficient savings does the selected GPU or CPU encoder transcode the video – including Smart Audio and optional 10-bit HDR color preservation."
      ),
      activeConfig: `${codecLabel} · ${backendLabel} · ${profileLabel} · ${audioLabel}${langFilterLabel}`,
    },
    {
      nr: 6,
      title: pick("Verifizierung & Auslieferung", "Verification & Delivery"),
      summary: pick(
        `Prüft fertigen ${codecLabel}-Stream, Laufzeit (max. 3 % / 5 s Toleranz) und echte Dateigröße. Erst nach bestandenem Check wird die Datei ins Zielverzeichnis gespeichert.`,
        `Checks the finished ${codecLabel} stream, duration (max 3% / 5s tolerance), and final file size. Only after passing all checks is the file saved to the destination folder.`
      ),
      activeConfig: settings.dryRun
        ? pick(
            `Testmodus aktiv: .${settings.videoCodec}.${settings.outputFormat} (Original bleibt unberührt)`,
            `Dry-Run active: .${settings.videoCodec}.${settings.outputFormat} (original stays untouched)`
          )
        : pick(
            `Ersetzen aktiv: *_tmp.${settings.outputFormat} + Byte-Vergleich -> Original ersetzen`,
            `Replace active: *_tmp.${settings.outputFormat} + byte verification -> replace original`
          ),
    },
  ];

  return (
    <div className="flex flex-col gap-4">
      <header
        className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-3"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div>
          <h1 className="text-base font-semibold tracking-tight">
            {pick("Ablauf & Logik – So arbeitet Bitcrimp", "Workflow & Logic – How Bitcrimp Works")}
          </h1>
          <p className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
            {pick(
              "Vereinfachte Übersicht, wie aus jedem Video die beste Qualität bei hoher Platzersparnis ermittelt wird – live mit deinen Einstellungen.",
              "Simplified overview of how Bitcrimp finds maximum quality with high space savings for each video – live with your settings."
            )}
          </p>
        </div>

        <button type="button" onClick={onOpenSettings} className="mp-btn">
          <Settings className="h-3.5 w-3.5" />
          {pick("Einstellungen anpassen", "Adjust Settings")}
        </button>
      </header>

      {/* Kernprinzip */}
      <section
        className="rounded border p-4"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div className="flex items-start gap-2.5">
          <ShieldCheck
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--mp-accent)" }}
          />
          <div className="flex flex-col gap-1.5 text-xs leading-relaxed">
            <h2
              className="text-xs font-semibold tracking-wide uppercase"
              style={{ color: "var(--mp-text-muted)" }}
            >
              {pick(
                "Das Kernprinzip: Qualitätsziel statt blindem CQ-Wert",
                "Core Principle: Quality Target Instead of Blind CQ Guessing"
              )}
            </h2>
            <p>
              {pick(
                "Jeder Film verhält sich anders: Ein sauberer Animationsfilm lässt sich extrem stark komprimieren, ein körniger Actionfilm braucht dagegen mehr Datenrate. Ein fester CQ-Wert wäre deshalb beim einen Video unnötig groß und beim nächsten sichtbar matschig.",
                "Every video behaves differently: a clean animated film compresses heavily, while grainy live action needs more bitrate. A fixed CQ would waste space on one file and blur details on the next."
              )}
            </p>
            <p className="tabular-nums">
              {pick("Darum testet ", "That is why ")}
              <strong>ab-av1</strong>{" "}
              {pick(
                "vor dem eigentlichen Encode in ~20–40 Sekunden verteilte Stichproben des Videos und sucht genau den höchsten (sparsamsten) CQ-Wert, der dein Qualitätsziel ",
                "tests short clips across the video in ~20–40 seconds and finds the highest (smallest) CQ value that still maintains your quality target "
              )}
              <strong>
                {metricLabel} ≥ {metricTarget}
              </strong>
              {pick(
                " noch hält. Würde die fertige Datei größer als ",
                ". If the predicted output exceeds "
              )}
              <strong>
                {maxEncodedPct.toFixed(0)}
                {pick(" %", "%")}
              </strong>{" "}
              {pick("des Originals werden (also weniger als ", "of the original (saving less than ")}
              <strong>
                {settings.minSavingsPercent}
                {pick(" %", "%")}
              </strong>{" "}
              {pick(
                " sparen), bricht Bitcrimp sofort nach den Stichproben ab und setzt die Datei auf die Merkliste – ohne eine Stunde Rechenzeit zu verschwenden.",
                "), Bitcrimp aborts right after sampling and skips the file – without wasting an hour encoding."
              )}
            </p>
          </div>
        </div>
      </section>

      {/* 6-Schritte-Pipeline */}
      <section className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
        {steps.map((step) => (
          <div
            key={step.nr}
            className="flex flex-col justify-between gap-2.5 rounded border p-3.5"
            style={{
              backgroundColor: "var(--mp-surface)",
              borderColor: "var(--mp-border)",
            }}
          >
            <div>
              <div className="flex items-center gap-2">
                <span
                  className="tabular-nums inline-flex h-5 w-5 shrink-0 items-center justify-center rounded text-[11px] font-semibold"
                  style={{
                    backgroundColor: "var(--mp-accent-soft)",
                    color: "var(--mp-accent)",
                  }}
                >
                  {step.nr}
                </span>
                <h3 className="text-xs font-semibold">{step.title}</h3>
              </div>
              <p
                className="mt-2 text-xs leading-relaxed"
                style={{ color: "var(--mp-text-muted)" }}
              >
                {step.summary}
              </p>
            </div>

            <div
              className="tabular-nums rounded border px-2.5 py-1.5 text-[11px]"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
                color: "var(--mp-text)",
              }}
            >
              {step.activeConfig}
            </div>
          </div>
        ))}
      </section>

      {/* Praxisbeispiele */}
      <section
        className="rounded border p-4"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <h2
          className="mb-2.5 text-xs font-semibold tracking-wide uppercase"
          style={{ color: "var(--mp-text-muted)" }}
        >
          {pick(
            "Wie die Logik im Alltag entscheidet (4 Beispiele)",
            "How the Logic Decides in Everyday Use (4 Examples)"
          )}
        </h2>

        <div className="overflow-x-auto rounded border" style={{ borderColor: "var(--mp-border)" }}>
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr
                className="border-b"
                style={{
                  backgroundColor: "var(--mp-surface-subtle)",
                  borderColor: "var(--mp-border)",
                  color: "var(--mp-text-muted)",
                }}
              >
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Ausgangsvideo", "Source Video")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Was Stichproben ermitteln", "What Sample Analysis Finds")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Ergebnis", "Outcome")}
                </th>
              </tr>
            </thead>
            <tbody>
              <tr className="border-b" style={{ borderColor: "var(--mp-border)" }}>
                <td className="px-3 py-2 font-medium">
                  {pick("Älterer H.264-Film (1080p, 12 GB)", "Older H.264 Movie (1080p, 12 GB)")}
                </td>
                <td className="px-3 py-2">
                  {pick(
                    `CQ 31 erreicht ${metricLabel} ${metricTarget}, geschätzte Größe ~35 % (−65 % Platz).`,
                    `CQ 31 reaches ${metricLabel} ${metricTarget}, estimated size ~35% (-65% space).`
                  )}
                </td>
                <td className="px-3 py-2" style={{ color: "var(--mp-status-ok)" }}>
                  {pick(
                    "Wird mit CQ 31 in 10-Bit AV1 kodiert → ca. 4,2 GB bei gleicher Optik.",
                    "Encoded at CQ 31 in 10-bit AV1 → approx. 4.2 GB with identical visual quality."
                  )}
                </td>
              </tr>
              <tr className="border-b" style={{ borderColor: "var(--mp-border)" }}>
                <td className="px-3 py-2 font-medium">
                  {pick("Sehr körniger 4K-HDR-Film (25 GB)", "Grainy 4K HDR Movie (25 GB)")}
                </td>
                <td className="px-3 py-2">
                  {pick("Braucht CQ 24 für ", "Needs CQ 24 for ")}
                  {metricLabel} {metricTarget}
                  {pick(", spart trotzdem ~32 %. Dank ", ", still saves ~32%. With ")}
                  <code>aq-strength={settings.aqStrength}</code>{" "}
                  {pick(
                    "und HDR-Erhalt bleiben Haut, Korn & HDR-Farben sauber.",
                    "and HDR preservation, skin tones, grain & HDR colors stay intact."
                  )}
                </td>
                <td className="px-3 py-2" style={{ color: "var(--mp-status-ok)" }}>
                  {pick(
                    `Wird mit CQ 24 kodiert; max. ${settings.maxWorkers4k} 4K-Worker parallel (VRAM-Schutz).`,
                    `Encoded at CQ 24; max ${settings.maxWorkers4k} 4K workers in parallel (VRAM guard).`
                  )}
                </td>
              </tr>
              <tr className="border-b" style={{ borderColor: "var(--mp-border)" }}>
                <td className="px-3 py-2 font-medium">
                  {pick("Bereits sparsam kodiertes Video (2 GB)", "Already Efficiently Encoded Video (2 GB)")}
                </td>
                <td className="px-3 py-2">
                  {pick(
                    `Für ${metricLabel} ${metricTarget} wäre nur ~6 % Ersparnis möglich (unter deinem Limit von ${settings.minSavingsPercent} %).`,
                    `For ${metricLabel} ${metricTarget}, only ~6% savings would be possible (below your ${settings.minSavingsPercent}% minimum).`
                  )}
                </td>
                <td className="px-3 py-2" style={{ color: "var(--mp-status-warn)" }}>
                  {pick(
                    "Sofortiger Abbruch nach Voranalyse → Original bleibt erhalten & kommt auf die Merkliste.",
                    "Immediate abort after sampling → original stays untouched & is added to skip list."
                  )}
                </td>
              </tr>
              <tr>
                <td className="px-3 py-2 font-medium">
                  {pick(
                    "Altes SD-Video (z. B. .avi, ~250 MB, ~1,3 Mbit/s)",
                    "Old SD Video (e.g. .avi, ~250 MB, ~1.3 Mbps)"
                  )}
                </td>
                <td className="px-3 py-2">
                  {pick(
                    `Bereits stark komprimiert – für ${metricLabel} ${metricTarget} wäre die neue Datei oft größer statt kleiner.`,
                    `Already heavily compressed – meeting ${metricLabel} ${metricTarget} would often produce a larger file.`
                  )}
                </td>
                <td className="px-3 py-2" style={{ color: "var(--mp-status-warn)" }}>
                  {pick(
                    "Kein Fehler: Bitcrimp bricht nach wenigen Sekunden ab und schützt das Original automatisch.",
                    "Not an error: Bitcrimp stops after a few seconds and automatically protects the original."
                  )}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div
          className="mt-3 flex items-start gap-2.5 rounded border px-3 py-2.5 text-xs leading-relaxed"
          style={{
            backgroundColor: "var(--mp-surface-subtle)",
            borderColor: "var(--mp-border)",
          }}
        >
          <Info
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--mp-accent)" }}
            aria-hidden="true"
          />
          <div>
            <div className="font-semibold">
              {pick(
                "Gut zu wissen: Wann sparst du am meisten Platz?",
                "Good to know: Where do the biggest savings come from?"
              )}
            </div>
            <p className="mt-0.5" style={{ color: "var(--mp-text-muted)" }}>
              {pick(
                "Die größte Ersparnis (oft 30–70 %) entsteht bei größeren HD- und 4K-Videos mit hoher Datenrate (z. B. ältere H.264-Filme). Sehr kleine oder bereits stark komprimierte SD-Dateien (wie alte .avi-Videos mit ~1–2 Mbit/s) lassen sich bei voller Qualität oft nicht sinnvoll weiter schrumpfen – Bitcrimp überspringt sie daher absichtlich und verschwendet keine Rechenzeit.",
                "The largest space savings (often 30–70%) come from larger HD and 4K files with high bitrates (such as older H.264 movies). Small, heavily compressed SD files (like old ~1–2 Mbps .avi videos) rarely shrink further at high visual fidelity – so Bitcrimp intentionally skips them to save time and preserve quality."
              )}
            </p>
          </div>
        </div>
      </section>

      {/* Aktive Kurz-Zusammenfassung */}
      <section
        className="rounded border p-4"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div className="mb-2 flex items-center justify-between">
          <h2
            className="text-xs font-semibold tracking-wide uppercase"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Deine aktuell aktiven Regeln im Überblick", "Your Currently Active Rules")}
          </h2>
          <span
            className="inline-flex items-center gap-1 text-[11px]"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Encoder", "Encoder")} <ArrowRight className="h-3 w-3" />{" "}
            {pick("Qualität", "Quality")} <ArrowRight className="h-3 w-3" />{" "}
            {pick("Schutz", "Protection")}
          </span>
        </div>

        <div className="tabular-nums grid grid-cols-1 gap-2 text-xs sm:grid-cols-2 lg:grid-cols-3">
          <RuleItem
            label={pick("Video-Encoder", "Video Encoder")}
            value={`av1_nvenc 10-Bit (yuv420p10le → p010le) · ${profileLabel}`}
          />
          <RuleItem
            label={pick("Farbraum & Feinstruktur", "Color Space & Fine Detail")}
            value={`${hdrLabel} · aq=${settings.aqStrength}`}
          />
          <RuleItem
            label={pick("Qualitätsziel & Grenze", "Quality Target & Threshold")}
            value={`${metricLabel} ≥ ${metricTarget} · min. ${settings.minSavingsPercent}%`}
          />
          <RuleItem
            label={pick("Worker-Limits (VRAM)", "Worker Limits (VRAM)")}
            value={pick(
              `4K max. ${settings.maxWorkers4k} Worker · ≤ 1080p max. ${settings.maxWorkersHd} Worker`,
              `4K max ${settings.maxWorkers4k} workers · ≤ 1080p max ${settings.maxWorkersHd} workers`
            )}
          />
          <RuleItem
            label={pick("Ton & Container", "Audio & Container")}
            value={pick(
              `${audioLabel} · MKV (Untertitel & Kapitel erhalten)`,
              `${audioLabel} · MKV (Subtitles & Chapters preserved)`
            )}
          />
          <RuleItem
            label={pick("Sicherheitsmodus", "Safety Mode")}
            value={
              settings.dryRun
                ? pick("Testmodus aktiv (Originale bleiben unberührt)", "Dry-Run active (Originals stay untouched)")
                : pick("Ersetzen aktiv (Prüfung + Byte-Vergleich)", "Replace active (Checks + Byte comparison)")
            }
          />
        </div>
      </section>
    </div>
  );
}

function RuleItem({ label, value }: { label: string; value: string }) {
  return (
    <div
      className="rounded border px-3 py-2"
      style={{
        backgroundColor: "var(--mp-surface-subtle)",
        borderColor: "var(--mp-border)",
      }}
    >
      <div className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
        {label}
      </div>
      <div className="mt-0.5 font-medium">{value}</div>
    </div>
  );
}
