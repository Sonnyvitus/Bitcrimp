# Changelog

Alle relevanten Änderungen an **Bitcrimp** im Überblick.

## [Unreleased]

## [1.6.1] – 2026-12-20

> Weniger Fehler bei alten und beschädigten Videos: Bitcrimp kommt jetzt mit kaputten Zeitstempeln, kaputtem Ton und falschen Laufzeitangaben zurecht, egal bei welchem Codec oder Container.

### 🐛 Behoben
- **Abbruch „Non-monotonic DTS“:** Hatte eine Datei einzelne Bilder mit doppeltem oder rückwärts laufendem Zeitstempel, brach das Encoding kurz vor dem Ende ab. Diese Bilder (meist 1–3) werden jetzt verworfen, alle anderen bleiben erhalten. Betraf alte AVI, MPG und MP4.
- **Ton-Reparatur griff nicht:** Manche Ton-Fehler wurden nicht erkannt, weil ffmpeg sie mit einem anderen Fehlercode meldete. Jetzt zählt jede Fehlermeldung eines Ton-Decoders, egal welcher Codec.
- **Ton-Reparatur scheiterte selbst:** Kaputter Ton, der mitten im Film ein anderes Tonformat vortäuscht, ließ auch die Reparatur abbrechen. Solche Stellen werden jetzt übersprungen. Scheitert die Reparatur trotzdem, nennt Bitcrimp den echten Grund, statt den kaputten Ton ein zweites Mal zu versuchen.
- **Falsche Laufzeit-Abweichung:** Meldete eine Datei eine unsinnige Laufzeit (z. B. 122 Stunden bei 21 Minuten Bild), scheiterte die Prüfung. Jetzt zählt in solchen Fällen die Länge des Bildes.
- **Überlanger Ton:** Lief eine kaputte Tonspur Stunden über das Bild hinaus, wird sie jetzt auf die Bildlänge gekürzt. Das Bild bleibt vollständig.

| Vorher Fehler | Ursache | Jetzt |
|---|---|---|
| 13 | kaputte Zeitstempel | läuft durch |
| 2 | Ton-Fehler nicht erkannt / Reparatur abgebrochen | wird repariert |
| 2 | falsche oder überlange Laufzeit | läuft durch |

Tipp: Mit **Verlauf & Statistik** → **Fehler neu starten** lassen sich die bisher gescheiterten Videos erneut versuchen.

## [1.6.0] – 2026-12-20

> Verlauf & Statistik neu: anklickbare Zähler, der ganze Verlauf zum Durchblättern und zwei getrennte Platz-Zähler. Die Filmkorn-Messung ist genauer und lässt schlechte SD-Quellen aus.

### ✨ Neu
- **Zähler zum Anklicken:** „Ersetzt“, „Testmodus“, „Übersprungen“ und „Fehler“ sind jetzt Knöpfe. Ein Klick zeigt nur diese Videos, ein zweiter Klick wieder alle.
- **Ganzer Verlauf:** Bisher waren nur die letzten 300 Einträge sichtbar. Jetzt lässt sich der komplette Verlauf durchblättern.
- **Seit Programmstart oder gesamt:** Ein Umschalter zeigt entweder nur die Videos seit dem Start von Bitcrimp oder den gesamten Verlauf.
- **Zwei Platz-Zähler, getrennt leerbar:**

  | Zähler | zählt | leeren |
  |---|---|---|
  | Eingespart seit Programmstart | ab jedem Start neu | ein Klick, ohne Rückfrage |
  | Eingespart seit Installation | dauerhaft, auch nach „Verlauf leeren“ | mit Rückfrage; danach heißt er „seit *Datum*“ |

### 🔧 Verbessert
- **Filmkorn genauer gemessen:** Statt an 2 Stellen misst Bitcrimp je nach Länge an 2–8 Stellen à 2 s, gleichmäßig verteilt und ohne Vor- und Abspann. Szenen zählen nach ihrer Länge. Korn wird nur eingetragen, wenn mindestens die Hälfte der gemessenen Zeit Korn zeigt; dunkle Szenen ohne messbares Korn drücken die Stärke nicht mehr. Es müssen mindestens die Hälfte der Messstellen verwertbar sein, eine kaputte Stelle bricht die Messung nicht mehr ab. Die Messung dauert dadurch etwas länger.
- **Kein Filmkorn bei schlechten Quellen:** Bei sehr kleiner Auflösung (unter 640×360) und bei stark komprimierten Videos würde die Messung Blockartefakte und Kompressionsrauschen für Korn halten. Bitcrimp prüft deshalb die Datenrate pro Bildpunkt, umgerechnet auf die Effizienz des Codecs:

  | Quelle | Korn nur ab (H.264-Maßstab) | Beispiel ohne Korn |
  |---|---|---|
  | SD (unter 1280×720) | 0,15 Bit pro Bildpunkt | Xvid-Rip 640×480 mit 1 Mbit/s |
  | HD und 4K | 0,05 Bit pro Bildpunkt | 1080p H.264 mit 1,5 Mbit/s |

  SD ohne bekannte Datenrate bekommt sicherheitshalber kein Korn. Im Log steht dann „Quelle zu niedrige Qualität“.
- **Merkliste leeren:** Der Knopf heißt jetzt so (vorher „Alle zurücksetzen“), der Knopf je Eintrag heißt „Entfernen“. Die Rückfragen nennen die Anzahl der Einträge.

### 🐛 Behoben
- **Falsche Zahlen im Verlauf:** Die Zähler oben zählten nur die zuletzt geladenen 300 Einträge, nicht den ganzen Verlauf.
- **Irreführende Leer-Meldung:** Fand ein Filter oder die Suche nichts, stand dort „Noch keine Verlaufseinträge vorhanden“. Jetzt: „Keine Einträge für diese Auswahl“.
- **Einheitliche Namen:** Das Dashboard nennt den Gesamtzähler wie der Verlauf („Eingespart seit Installation“), aus „Sitzung“ wurde „Fertig seit Start“.

## [1.5.12] – 2026-12-19

> Neuer Schalter „Filmkorn wiederherstellen“: Haut und feine Strukturen sehen fast wie im Original aus.

### ✨ Neu
- **Filmkorn wiederherstellen:** NVENC glättet feines Korn und Hautstruktur weg. Mit dem neuen Schalter in den Einstellungen misst Bitcrimp nach dem Encode an zwei kurzen Ausschnitten, wie viel Korn im Original fehlt, und trägt es als AV1-Korn-Beschreibung in die Datei ein. Der Player legt das Korn beim Abspielen wieder darüber, die Bilddaten bleiben unverändert.

  | | |
  |---|---|
  | Größe | ca. +1–2 % (nur Helligkeits-Korn) |
  | Zeit | ca. 20 s pro 1080p-Video, wenige Sekunden bei SD |
  | Standard | aus |
  | ausgenommen | HDR- und Halbbild-Videos |

  Dafür lädt Bitcrimp beim Einschalten einmalig das Werkzeug grav1synth (~95 MB). Geht beim Korn etwas schief, bleibt das Encode einfach ohne Korn.

## [1.5.11] – 2026-12-19

> Encodes zeigen die Farben jetzt wie das Original: Haut wirkt nicht mehr blasser.

### 🐛 Behoben
- **Blassere Farben im Encode:** Viele Videos haben keine Farbangabe. Der Player musste raten, wie er die Farben umrechnet, und tat das bei AV1 anders als beim Original (H.264). Haut sah dadurch blasser aus, obwohl die Bilddaten gleich waren. Jedes Encode bekommt jetzt eine vollständige Farbangabe: die der Quelle, fehlende Werte nach Auflösung.

  | Quelle ohne Angabe | Farbangabe im Encode |
  |---|---|
  | HD (ab 720p) | BT.709 |
  | SD, PAL (576 Zeilen) | BT.601 (PAL) |
  | übriges SD | BT.601 (NTSC) |

  Die Angabe wird nur eingetragen, die Bilddaten bleiben unverändert. Kein Mehrplatz, keine Qualitätsänderung.

## [1.5.10] – 2026-12-19

> Lange Dateinamen und Pfade bleiben in ihrer Spalte, auch wenn das Fenster klein ist.

### 🐛 Behoben
- **Überlappende Dateinamen bei kleinem Fenster:** Lange Pfade ohne Leerzeichen liefen in Verlauf und Warteschlange über ihre Spalte hinaus in die Nachbarspalten. Dateinamen brechen jetzt notfalls mitten im Wort um. Die zweite Zeile zeigt nur noch den Ordner, einzeilig und an der Spaltenkante abgeschnitten (der volle Pfad steht im Tooltip). Im Dashboard schieben lange Dateinamen die Werte rechts nicht mehr zusammen.

## [1.5.9] – 2026-12-19

> Neuer Standard für das Qualitätsziel: VMAF 95 statt 95,5.

### 🔧 Verbessert
- **VMAF-Ziel 95 als Standard:** Wie bei ab-av1. Gegenüber 95,5 werden die Dateien rund 9 % kleiner, ein Unterschied zum Original ist praktisch nicht sichtbar. Bestehende Einstellungen bleiben unverändert. Der Hinweis in den Einstellungen nennt jetzt 95 und 94 als sinnvolle Werte.

## [1.5.8] – 2026-12-19

> Der Ton wird nie mehr größer als im Original, und die Vorhersage „wäre größer“ rechnet den Ton genau so wie das echte Encode.

### 🔧 Verbessert
- **Intelligentere Ton-Automatik:** Opus bekommt nie mehr Bitrate als das Original. Bisher wurde Stereo immer mit 112 kbit/s kodiert, auch wenn das Original nur 64 kbit/s hatte, und die Datei wurde dadurch größer.

  | Ton im Original | bisher | jetzt |
  |---|---|---|
  | WMA 64k Stereo | Opus 112k | Opus 64k |
  | WMA 32k Mono | Opus 64k | Opus 32k |
  | MP3 bis 128k Stereo | Opus 112k | 1:1 kopiert, ohne Verlust |
  | AC3/DTS Stereo, AAC über 128k | Opus 112k | Opus 112k |

- **Puffer für Grenzfälle:** Die Vorhersage aus wenigen Proben kann um bis zu 17 % danebenliegen. Vorab übersprungen wird darum erst, wenn sie mehr als 10 Prozentpunkte unter der Mindest-Ersparnis liegt. Grenzfälle werden kodiert, danach entscheidet die exakte Prüfung mit dem echten Minimum.

### 🐛 Behoben
- **Ton-Schätzung der Vorhersage:** Die Vorhersage „wäre größer“ rechnete den Ton mit einer eigenen Regel, z. B. Mono immer mit 112 kbit/s. Bei kleinen alten Videos lag sie dadurch um 10–14 % zu hoch. Jetzt nutzen Vorhersage und Encode dieselbe Regel.

## [1.5.7] – 2026-12-19

> Alte SD-Videos werden wieder fair bewertet und verlieren beim Kodieren keine Bilder mehr.

### 🐛 Behoben
- **Verlorene Bilder bei alten WMV/ASF-Dateien:** Meldet eine Datei eine falsche Bildrate (z. B. 29 statt 29,97), hat ffmpeg im fertigen Video Bilder verworfen, um auf die gemeldete Rate zu kommen. Gemessen an einer max-hardcore-Datei: 550 von 17.303 Bildern (3 %). Jetzt wird jedes Bild 1:1 übernommen, wie es ab-av1 schon immer macht.
- **Unsinnige VMAF-Werte um 15:** Dieselbe Ursache hat in der Voranalyse Encode und Original gegeneinander verschoben. Solche Videos galten als „VMAF unerreichbar“, obwohl die Qualität stimmte.

### 🔧 Verbessert
- **SD-Videos werden in echter Größe gemessen:** Für VMAF wird nur noch höchstens 1,5-fach hochgerechnet (720p → 1080p, 1440p → 4K). Bei kleineren Videos hat die Hochrechnung vor allem Blöcke und Rauschen der alten Quelle vergrößert. VMAF 95,5 war dann nur mit Dateien erreichbar, die größer waren als das Original.

  | 320×240-WMV, Ziel VMAF 95,5 | Ergebnis |
  |---|---|
  | auf 1080p hochgerechnet (bisher) | unerreichbar oder bis zu 3× so groß |
  | echte Größe (jetzt) | 6–41 % kleiner |

## [1.5.6] – 2026-12-19

> Fehlende Schreibrechte im Ordner werden jetzt vor dem Kodieren erkannt, statt erst nach minutenlangem Encoding.

### 🔧 Verbessert
- **Schreibrecht-Prüfung vor dem Kodieren:** Darf Bitcrimp im Ordner der Quelldatei nicht schreiben (z. B. NAS-Ordner mit Rechten 755), scheiterte das Ersetzen bisher erst nach dem ganzen Encoding mit „Zugriff verweigert“. Bei Tonfehlern sah es dann sogar wie ein gescheiterter Reparaturversuch aus. Jetzt prüft Bitcrimp vorher kurz mit einer Testdatei und meldet verständlich, welcher Ordner betroffen ist.

## [1.5.5] – 2026-12-19

> Updates installieren sich wieder zuverlässig, auch wenn beim Klick auf „Installieren“ gerade Encodes laufen.

### 🐛 Behoben
- **Update wurde oft nicht installiert:** Der Installer beendete Bitcrimp mit `taskkill /T`, also samt allen Kindprozessen. Beim Auto-Update ist der Installer selbst ein Kindprozess von Bitcrimp. Brauchte Bitcrimp beim Beenden etwas länger (z. B. wegen laufender Encodes), beendete sich der Installer dadurch selbst: Bitcrimp war zu, das Update aber nicht installiert. Jetzt wartet der Installer bis zu 60 Sekunden, bis Bitcrimp sich beendet hat, und beendet nur Bitcrimp selbst.

### 🔧 Verbessert
- **Temp-Ordner aufgeräumt:** Alte Update-Installer (je ca. 7 MB) werden beim nächsten Update gelöscht, statt sich im Temp-Ordner zu sammeln.

## [1.5.4] – 2026-12-19

> ffmpeg und ab-av1 aktualisieren sich beim Start von selbst, die Update-Prüfung erkennt neue ffmpeg-Builds zuverlässig, und VMAF bewertet kleine Videos jetzt realistisch.

### ✨ Neu
- **Automatisches Tool-Update beim Start:** Ist „Automatisch nach Updates suchen“ an, lädt Bitcrimp neuere ffmpeg- und ab-av1-Versionen beim Programmstart selbst. Das passiert nur, solange kein Job läuft. Ein Hinweis oben im Fenster zeigt, was aktualisiert wurde.

### 🔧 Verbessert
- **Update-Prüfung für ffmpeg:** Bisher wurde nur die Hauptversion verglichen (9.1 gegen 9.1), neue Builds mit Fehlerkorrekturen blieben unentdeckt. Jetzt vergleicht Bitcrimp das Build-Datum und fragt bei GitHub, ob es seit dem installierten Build neue Änderungen am ffmpeg-Zweig gibt. Ohne echte Änderungen wird nicht neu geladen. Die installierte Version zeigt das Build-Datum, z. B. „9.1 (Build 18.12.2026)“.

### 🐛 Behoben
- **VMAF bei kleinen Videos zu nachsichtig:** Die RAM-Voranalyse hat SD-Videos ohne Hochrechnen gemessen. Dann liegt VMAF fast unabhängig vom CQ bei etwa 99, und Bitcrimp wählte fast immer die stärkste Kompression. Jetzt werden Videos unter 1728×972 für die Messung auf 1080p hochgerechnet, so wie man sie auf einem großen Bildschirm sieht. 1080p und 4K ändern sich nicht.

  | CQ (640×480-Clip) | vorher | jetzt |
  |---|---|---|
  | 36 | 99,2 | 96,9 |
  | 44 | 99,1 | 95,1 |
  | 48 | 99,0 | 93,9 |

- **VMAF auf dem SSD-Weg anders gemessen:** ab-av1 0.12 nahm das neue Modell v1.0.16. Jetzt nutzen beide Wege v0.6.1 mit derselben Hochrechnung, am echten Clip geprüft mit identischen Werten.

## [1.5.3] – 2026-12-19

> MPEG-Videos werden wieder komplett im RAM analysiert, die Warteschlange zeigt laufende Transcodes richtig an, und Dashboard sowie Warteschlange aktualisieren sich flüssiger.

### 🐛 Behoben
- **MPEG-Dateien (`.mpg`) landeten auf der SSD:** Der Probenschnitt für die RAM-Voranalyse brach bei MPEG-Videos mit „unknown timestamp“ ab, Bitcrimp wich dann still auf die SSD aus. Fehlende Zeitstempel werden jetzt schon beim Einlesen erzeugt. Gegentest: 36 zufällige Videos (mkv, wmv, mp4, avi, m4v, mpg) laufen alle über den RAM.
- **„Im Transcode“ zeigte immer 0:** Die Warteschlange las den Status aus der Datenbank, in der während der Verarbeitung nur „Analysiert“ steht. Zähler und Status-Abzeichen nutzen jetzt den Live-Status der laufenden Jobs.

### 🔧 Verbessert
- **Flüssigere Live-Anzeige:** Bei laufenden Jobs aktualisieren sich Fortschritt, Restzeit und Status 4× pro Sekunde statt 1×. GPU- und CPU-Werte werden weiterhin nur 1× pro Sekunde gemessen, im Leerlauf bleibt es bei 1×, deshalb steigt die CPU-Last kaum.
- **Logdatei `bitcrimp.log`:** Warnungen wie „weiche auf SSD aus“ landen jetzt in `bitcrimp.log` neben `bitcrimp.db` (über 5 MB wird sie beim Start nach `.old` verschoben). Vorher waren sie unsichtbar.

## [1.5.2] – 2026-12-19

> Viel mehr Platzersparnis: Ein Messfehler bei der VMAF-Qualitätsprüfung ließ unzählige Videos fälschlich als „Qualitätsziel unerreichbar“ durchfallen. Außerdem repariert Bitcrimp kaputten Ton in alten AVI-Dateien jetzt selbst.

### 🐛 Behoben
- **Falsches „VMAF-Ziel unerreichbar“:** Bei manchen Proben verglich die Qualitätsmessung versetzte Bilder (Encode-Bild 5 mit Original-Bild 6), weil die geschnittenen Proben unsaubere Zeitstempel hatten. Einzelne Bilder bekamen dann Werte von 0–50 statt ~99. Dadurch galten Videos selbst bei bester Qualität (CQ 14–18) als „unerreichbar“ und wurden übersprungen, oder sie wurden mit unnötig niedrigem CQ (zu groß) kodiert. Encode und Original werden jetzt bildgenau nach Reihenfolge gepaart.

  | Beispiel (1080p) | vorher | jetzt |
  |---|---|---|
  | VMAF bei CQ 18 | 88,9 → übersprungen | 99,8 |
  | Ziel 95,5 erreicht bei | – | ca. CQ 38 |

- **Kaputter Ton in alten AVI-Dateien:** Beschädigte mp3/ac3-Pakete (`Header missing`, `Invalid data found`) ließen den Encode sofort abbrechen. Bitcrimp erkennt diesen Fehler jetzt und startet automatisch einen zweiten Versuch: Der Ton wird fehlertolerant gelesen, verlustfrei zwischengespeichert und dann normal kodiert.
- **Gelöschte oder umbenannte Dateien:** Wird eine Datei nach dem Einreihen gelöscht oder umbenannt, verschwindet der Eintrag jetzt still aus der Warteschlange, statt als „Fehlgeschlagen“ im Verlauf zu landen.

## [1.5.1] – 2026-12-15

> Falscher Alarm „Defekte Videodatei“ bei umbenannten MP4-Dateien behoben: Bitcrimp erkennt jetzt den echten Container statt nur der Dateiendung.

### 🐛 Behoben
- **MP4-Dateien mit `.mkv`-Endung:** Videos, die intern ein MP4-Container sind, aber `.mkv` heißen, wurden beim RAM-Encode fälschlich als Matroska eingelesen und als „Defekte Videodatei“ gemeldet. Bitcrimp liest jetzt das echte Format per `ffprobe` aus und packt solche Dateien beim Einlesen verlustfrei nach Matroska um.
- **Zusätzliche Sicherheitsprüfung:** Das Matroska-Format wird nur noch erzwungen, wenn die Datei tatsächlich mit einem Matroska-Header beginnt.

## [1.5.0] – 2026-12-15

> Dauerhafte, intelligente Ordner-Überwachung direkt in der Warteschlange – findet neue, noch unverarbeitete Videos automatisch und schont NAS sowie laufende Downloads.

### ✨ Neu
- **Überwachte Ordner in der Warteschlange:** Lokale Ordner und NAS-/SMB-Freigaben dauerhaft über eine kompakte, einklappbare Karte eintragen, einzeln aktivieren/pausieren, im Explorer öffnen oder jederzeit manuell prüfen.
- **Flexibler Zeitplan:** Automatische Prüfung im wählbaren Intervall (**5 / 15 / 30 / 60 Min.**) sowie optional direkt beim Programmstart.
- **Intelligente Erkennung:** Bereits verarbeitete Videos (inkl. Testmodus-Originale und erzeugter Ausgabedateien), Merklisten-Einträge und Einträge in der Warteschlange werden automatisch übersprungen. Ändert sich die Dateigröße, wird die Datei wieder als neu erkannt.
- **Download- & Kopierschutz:** Frisch geänderte Dateien (< 30 Sekunden Ruhezeit) werden automatisch zurückgestellt, bis sie vollständig geschrieben sind.
- **Optionaler Auto-Start:** Neue Funde landen standardmäßig sicher in der Warteschlange – mit dem Schalter **„Automatisch starten“** läuft die Verarbeitung auf Wunsch direkt los.

## [1.4.0] – 2026-12-13

> SSD-schonender RAM-Workflow ohne manuelle RAM-Disk: Qualitätsmessungen und Quellpuffer laufen direkt im freien System-RAM.

### ✨ Neu
- **Sample-First-Qualitätsmessung im RAM:** Vorab werden nur 3–5 kurze Ausschnitte (8–10 s) direkt im Arbeitsspeicher analysiert (`idet` + VMAF/XPSNR über Pipes) – **0 Bytes SSD-Schreiblast** für verworfene Tests und übersprungene Videos.
- **Dynamischer RAM-Quellpuffer:** Bei genügend freiem Arbeitsspeicher (≥ 8 GiB Reserve) wird die Quelldatei direkt im RAM gepuffert und kodiert; nur die fertige Ausgabedatei landet auf der SSD.
- **Single-Pass-Remux im SSD-Fallback:** Container-Bereinigung und Sprachfilter schreiben im SSD-Fallback jetzt in einem Durchgang statt doppelt.

### 🔧 Verbessert
- **Einfachere Einstellungen & Dashboard:** Manuelle RAM-Disk-Einstellungen wurden entfernt, da System-RAM nun vollautomatisch genutzt wird (bestehende Datenbanken bleiben voll kompatibel).
- **Geringere Datenbank- & Cache-Schreiblast:** SQLite nutzt Memory-Temp-Store, 64 MiB Page-Cache und einen RAM-Cache für Einstellungen; `ab-av1` schreibt keine unnötigen Cache-Dateien mehr.

## [1.3.0] – 2026-12-12

> Automatischer System-RAM-Schutz für parallele Worker und einfachere Standard-Einrichtung ohne zwingende RAM-Disk.

### ✨ Neu
- **System-RAM-Schutz im Scheduler:** Neben freiem GPU-VRAM wird jetzt auch der freie Arbeitsspeicher (inkl. 2 GiB Reserve) geprüft, bevor zusätzliche parallele Worker starten.

### 🔧 Verbessert
- **SSD-Arbeitsordner als Standard:** Laufende Jobs nutzen ab Werk direkt `C:\Temp_Encode` inklusive Windows-RAM-Cache.
- **Optionale RAM-Disk aufgeräumt:** Die RAM-Disk-Einstellungen sitzen nun im eingeklappten Expertenbereich und erscheinen nur noch im Dashboard, wenn aktiv.

## [1.2.4] – 2026-12-12

### Behoben
- **Widersprüchliche Ersparnis-Meldungen bei übersprungenen Videos (`src/media/ab_av1.rs`, `src/media/mod.rs`, `src/ui/i18n.rs`):** Nach einem Abbruch der `crf-search`-Stichprobe wertet Bitcrimp jetzt alle getesteten Stichproben statt blind dem letzten Zwischenversuch aus. Hatte ein Versuch das Qualitätsziel erreicht, wird nur dessen (tatsächlich unter dem Minimum liegende) Ersparnis gemeldet; wurde das Qualitätsziel bei keinem getesteten CQ erreicht, erscheint eine klare Meldung mit maximal erreichtem CQ/Score statt einer irreführenden Ersparnis-Zahl.

### Geändert
- **Klare Farbcodierung in Verlauf & Merkliste (`src/ui/theme.rs`, `src/ui/history.rs`):** Unterschiedliche Status- und Überspring-Gründe erhalten eigene ruhige Semantik-Farben (Grün: Ersetzt, Blau: Testmodus/Namenskollision, Rot: Fehler/Prüfung fehlgeschlagen, Amber: Ersparnis unter Minimum, Rostorange: Wäre größer als Original, Violett: Qualitätsziel nicht erreichbar, Grau: Bereits Ziel-Codec/Zu klein/Manuell) über Status-Badge, Kurzbegründung, Ersparnis-Wert und Log-Button.

## [1.2.3] – 2026-12-12

### Behoben
- **FFmpeg-/FFprobe-Download & GitHub-API-Robustheit (`src/media/tools.rs`):** Der Tool-Downloader nutzt jetzt den aktuellen GitHub-Endpoint `FFmpeg-Builds/FFmpeg-Builds`, streamt große Archive speicherschonend direkt auf die Platte (statt ~205 MB im RAM zu puffern) und wiederholt Anfragen automatisch mit IPv4-Fallback, um Verbindungsabbrüche (`error sending request`) beim Download über GitHub/Azure zu vermeiden.

### Hinzugefügt
- **Echter Online-Versionsabgleich für `ab-av1`, `ffmpeg` & `ffprobe` (`src/media/tools.rs`, `src/service.rs`, `src/ui/settings.rs`, `src/ui/mod.rs`):** „Auf Updates prüfen“ (und beim Start mit aktiviertem Auto-Update-Check) gleicht die lokal gefundenen Versionen jetzt gegen die aktuellen GitHub-Releases ab. Die Tabelle in den Einstellungen zeigt nun getrennt die Spalten **Status** (`Aktuell`, `Update verfügbar`, `Installiert (ungeprüft)`, `Installiert (Offline)`, `Fehlt`), **Installiert**, **Neueste** und **Aktiver Pfad** statt nur pauschal „Bereit“.

### Geändert
- **Klarer Hinweis zu HDR10/HLG vs. Dolby Vision (`src/ui/settings.rs`):** Der Tooltip der HDR-Option erklärt jetzt eindeutig, dass statische HDR10/HLG/BT.2020-Metadaten in 10-Bit-Encodes erhalten bleiben, dynamisches Dolby Vision (RPU) beim Neukodieren über FFmpeg/ab-av1 jedoch nicht übernommen wird (DV-Dateien bleiben per Standard-Skip für HEVC/AV1 ohnehin unangetastet).

## [1.2.2] – 2026-12-12

### Hinzugefügt
- **Warteschlange: Ausgewählte Videos ganz nach vorne/hinten verschieben (`src/ui/queue.rs`, `src/db/mod.rs`, `src/service.rs`, `src/ui/icons.rs`):** In der Werkzeugleiste der Warteschlange erscheinen bei ausgewählten wartenden/pausierten Videos die Buttons „Nach vorne (N)“ und „Nach hinten (N)“, um einzelne oder mehrere Einträge inklusive Prioritätsanpassung direkt an den Anfang oder ans Ende der Jobreihenfolge zu setzen.
- **Verlauf und Langzeitstatistik getrennt zurücksetzen (`src/db/schema.sql`, `src/db/mod.rs`, `src/ui/history.rs`, `src/ui/dashboard.rs`, `src/ui/charts.rs`):** „Verlauf leeren“ löscht jetzt ausschließlich die Verlaufsliste, während der gesamte eingesparte Speicherplatz seit Installation und die Ergebnisverteilung in `app_stats` erhalten bleiben. Über den neuen Button „Statistik zurücksetzen“ lassen sich die Langzeitzähler unabhängig vom Verlauf auf 0 zurücksetzen.

### Geändert
- **Verständlichere Kurz-Angaben bei aktiven Dashboard-Workern (`src/ui/dashboard.rs`):** Statt kryptischer Rohwerte zeigen aktive Worker nun knappe, selbsterklärende Angaben (`Video: 1080p`, `Stufe: CQ 37`, `Ziel: VMAF 95,5`, `Job: 42 %`) inklusive hilfreicher Tooltips für RAM/SSD-Staging und Qualitätsstufe.

### Behoben
- **Fehlgeschlagene Verlaufseinträge bei Pfadvarianten zuverlässig aktualisiert (`src/db/mod.rs`, `src/service.rs`):** Der Abgleich fehlgeschlagener Verlaufseinträge bei erfolgreichem Wiederholungslauf normalisiert jetzt Dateipfade (Groß-/Kleinschreibung, `/` vs. `\`, `\\?\`-Präfix) und bereinigt beim App-Start automatisch eventuell noch verbliebene Alt-Fehlereinträge bereits erfolgreich verarbeiteter Videos.

## [1.2.1] – 2026-12-12

### Geändert
- **Echte Release-Notes auf GitHub & im Auto-Updater (`.github/workflows/release.yml`, `AGENTS.md`):** Der Release-Workflow extrahiert bei jedem Release-Tag automatisch den passenden Abschnitt aus `CHANGELOG.md` nach `release-notes.md` und nutzt ihn sowohl als vollständigen Release-Text auf GitHub (`body_path`) als auch für `notes` in `latest.json` (kein Platzhalter mehr).

## [1.2.0] – 2026-12-12

### Hinzugefügt
- **100 % native Rust-GUI (`iced 0.14` mit `wgpu` + `tiny-skia` Fallback):** Tauri 2, TypeScript, React, Vite und WebView2 wurden vollständig entfernt. Das gesamte Projekt läuft jetzt als schlankes natives Rust-Binary direkt auf dem OS-Grafiktreiber (`DirectX 12`/`Vulkan`) mit 0 % Leerlauf-Redraws.
- **GPU-beschleunigte Live-Graphen im Dashboard & Ablauf (`src/ui/charts.rs`, `src/ui/dashboard.rs`, `src/ui/pipeline.rs`):**
  - 2-Minuten-Live-Verlaufsgraph (`TelemetryChart`) mit Umschalter (`FPS` vs. `GPU & CPU %` inkl. VRAM-Linie), Eased-Gradient-Fills und interaktiven Hover-Tooltips.
  - Ersparnis- & Ergebnis-Chart (`SavingsChart`) für die letzten 24 abgeschlossenen Encodes (mit Ø-Referenzlinie und Hover-Details zu Dateiname, GB-Ersparnis & CQ) sowie Verteilungs-Ansicht.
  - Kompakte Auslastungs-Gauges (`mini_gauge`) unter jedem Hardware-Sensor und ein Vektor-Flussdiagramm (`pipeline_flow_chart`) unter „Ablauf & Logik“.
- **Nativer Rust-Auto-Updater & schlanker NSIS-Workflow (`src/updater.rs`, `installer/bitcrimp.nsi`, `.github/workflows/release.yml`):** GitHub-Update-Check (`latest.json` + Releases-API-Fallback), SHA-256-Prüfung, Streaming-Download mit Retry sowie native Ordnerdialoge über `rfd` und automatische Windows-Light/Dark-Theme-Erkennung über `dark-light`.

### Geändert
- **Projektstruktur in den Repository-Root verschoben (`Cargo.toml`, `build.rs`, `src/`):** Kein `src-tauri/`-Unterordner und kein `node_modules/` mehr nötig; direkte Anbindung der UI an `AppCore` (`src/service.rs`) ohne IPC-/JSON-Serialisierung.
- **Alle 5 Views, Modals & Workflows vollständig in Rust portiert (`src/ui/*.rs`):** Inklusive Windows-11-Workstation-Palette, gestochen scharfer SVG-Icons, Sortierung, Paginierung, Shift+Klick-Mehrfachauswahl, Drag-&-Drop-Ordnerscan, `LogModal` (mit Clipboard-Copy), `ChangelogModal`, `ConfirmDialog` und DE/EN-Umschaltung.

## [1.1.4] – 2026-12-12

### Hinzugefügt
- **Netzlaufwerk- & Laufwerks-Ausfallschutz (`media/tools.rs`, `models/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** Ist ein Laufwerk oder UNC-Share (z. B. `Z:\` oder `\\NAS\Share`) plötzlich nicht mehr erreichbar, pausiert der Scheduler automatisch mit einem Hinweisbanner im Dashboard (inkl. „Fortsetzen“-Button) statt die Warteschlange mit Hunderten Fehlern abzuarbeiten.

### Behoben
- **Vollständiger Prozessbaum-Abbruch beim Klick auf „Abbrechen“ (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/idet.rs`, `media/mod.rs`):** Unter Windows beendet Bitcrimp laufende Jobs jetzt per `taskkill /F /T /PID` inklusive aller von `ab-av1.exe` gestarteten `ffmpeg.exe`-Unterprozesse, und auch die Interlace-Prüfung (`idet`) ist direkt abbrechbar – es bleiben keine verwaisten FFmpeg-Worker mehr aktiv.
- **Größenschutz nach Kodierung als „Übersprungen“ statt „Fehler“ (`error.rs`, `media/safe_replace.rs`, `media/mod.rs`):** Unterschreitet das fertig kodierte Video die konfigurierte Mindestersparnis oder wird größer als das Original (`AppError::InsufficientSavings`), verbucht Bitcrimp den Job nun sauber als „Übersprungen“ inkl. Merkliste statt als roten Fehler.

### Geändert
- **Kurzbegründung im Verlauf auf einen Blick (`lib/format.ts`, `views/HistoryView.tsx`):** Unter dem Status-Badge bei „Übersprungen“ und bekannten „Fehler“-Fällen zeigt der Verlauf jetzt direkt eine knappe, einzeilige Ursache (z. B. `Wäre größer`, `Unter Minimum (< 12 %)`, `Bereits AV1`, `Datei/Laufwerk nicht gefunden`).

## [1.1.3] – 2026-12-12

### Behoben
- **Windows-Neustart-/Shutdown-Abbruch nicht mehr als Job-Fehler gewertet (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/ffprobe.rs`, `media/idet.rs`, `scheduler/engine.rs`):** Wird ein laufender Encode- oder Analyse-Prozess beim Herunterfahren bzw. Windows-Update-Neustart vom Betriebssystem beendet (z. B. Exit-Code `1073807364` / `0x40010004`), erkennt Bitcrimp dies jetzt als Unterbrechung (`Cancelled`) und setzt die betroffenen Jobs sauber zurück auf `Wartend` statt sie als fehlgeschlagen zu markieren.
- **Panic-Crash-Log ergänzt (`src-tauri/src/lib.rs`):** Unerwartete Rust-Panics werden zusätzlich mit UTC-Zeitstempel in `crash.log` neben `bitcrimp.db` protokolliert.

### Geändert
- **Fehlgeschlagene Jobs direkt in den Verlauf verschoben (`scheduler/engine.rs`, `db/mod.rs`, `views/QueueView.tsx`, `App.tsx`):** Jobs, die mit einem echten Fehler abbrechen, werden nun sofort aus der Warteschlange entfernt und nur noch im Bereich „Verlauf & Statistik“ geführt (inkl. Neustart-Möglichkeit). In der Warteschlange bleiben ausschließlich anstehende und aktuell laufende Jobs; bestehende Alt-Fehler aus der Warteschlange werden beim App-Start automatisch in den Verlauf überführt und dort bereinigt.

## [1.1.2] – 2026-12-11

### Behoben
- **Auto-Updater unter Windows stabilisiert (`src-tauri/Cargo.toml`, `src/App.tsx`, `src/views/DashboardView.tsx`):** Updater und HTTP-Client nutzen unter Windows jetzt natives Schannel-TLS (`native-tls`) statt `rustls`, wiederholen fehlgeschlagene Downloads automatisch einmalig und zeigen eventuelle Update-Fehler inkl. „Erneut versuchen“ direkt im Dashboard-Banner an.

## [1.1.1] – 2026-12-11

### Hinzugefügt
- **Update-Hinweis direkt im Dashboard (`App.tsx`, `views/DashboardView.tsx`):** Steht beim Start über die automatische GitHub-Prüfung ein Update bereit, erscheint direkt oben im Dashboard ein Hinweisbanner mit Buttons für „Jetzt aktualisieren“, „Was ist neu?“ und zum Ausblenden.
- **Zweisprachige GitHub-Dokumentation (`README.md`, `README.de.md`):** Die GitHub-Hauptseite (`README.md`) ist jetzt auf Englisch verfasst, ergänzt um die deutsche Version (`README.de.md`) mit direktem Sprach-Umschalter im Header.

### Geändert
- **Laufwerksneutrale Bezeichnungen (`views/DashboardView.tsx`, `lib/format.ts`, `media/mod.rs`, `views/PipelineView.tsx`, `views/SettingsView.tsx`):** Begriffe wie „5. NAS“, „NAS-I/O frei“, „NAS-Kopie“ oder „Warte auf NAS-Lesezugriff“ wurden durch neutrale Bezeichnungen („5. Speichern“, „Speicher-I/O frei“, „Speichern“, „Warte auf Lese-/Schreibzugriff...“) ersetzt, sodass auch Nutzer ohne NAS direkt klarkommen.
- **Verlauf aktualisiert bestehende Fehlereinträge (`db/mod.rs`):** Wird ein fehlgeschlagenes Video erneut angestoßen, aktualisiert Bitcrimp den bestehenden Fehlereintrag im Verlauf direkt mit dem neuen Ergebnis (Erfolg, Übersprungen oder aktualisierte Fehlermeldung) und bereinigt die Statistik-Zähler ohne Doppelzählung.
- **Freundlichere Analyse-Statusmeldung (`media/mod.rs`):** Während der Qualitäts-Voranalyse zeigt das Dashboard nun verständlichere Hinweise wie „Ermittle optimale Qualität (Test 2 · CQ 23 · VMAF 90,3 · ca. 62 % kleiner)“ statt roher „Stichprobe #…“-Meldungen.
- **Flüssigere Restdauer-Anzeige (`scheduler/engine.rs`, `lib/format.ts`):** Worker- und Gesamt-Restzeit werden im Scheduler per exponentiellem gleitendem Durchschnitt (EMA) geglättet, zählen im 1-Sekunden-Takt weich herunter und vermeiden Rundungsartefakte wie „60 s“.

## [1.1.0] – 2026-12-10

### Hinzugefügt
- **Optionaler Sprachfilter für Tonspuren & Untertitel (`models/mod.rs`, `media/ffprobe.rs`, `media/preprocess.rs`, `media/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Über `keepAudioLanguages` und `keepSubtitleLanguages` (mit Schnell-Buttons in den Einstellungen) lassen sich unerwünschte Tonspuren und Untertitel vorab verlustfrei herausfiltern (inkl. `none` für alle Untertitel entfernen und Stumm-Schutz, falls keine Audiosprache passt).
- **Wählbares Ziel-Containerformat `.mkv` / `.mp4` (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `media/staging.rs`, `media/safe_replace.rs`, `media/scanner.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Nutzer können jetzt zwischen `MKV (Matroska)` und `MP4` wählen. Bei `MP4` setzt Bitcrimp automatisch `movflags=+faststart`, bei HEVC `tag:v=hvc1`, wandelt Text-Untertitel in `mov_text` und lässt nicht-MP4-kompatible Bild-Untertitel (PGS/VobSub/DVB) sicher aus.
- **In-App-Changelog-Ansicht (`lib/changelog.ts`, `components/ChangelogModal.tsx`, `Sidebar.tsx`, `SettingsView.tsx`, `App.tsx`):** Neue „Was ist neu – Changelog“-Ansicht direkt über die Seitenleiste (neben der Version) oder unter „App-Info & GitHub-Updates“, inklusive Anzeige der Release-Notes zu verfügbaren GitHub-Updates.
- **Universelle GPU- & Codec-Unterstützung (`models/mod.rs`, `media/encoders.rs`, `media/ab_av1.rs`, `media/mod.rs`, `media/staging.rs`, `media/safe_replace.rs`, `scheduler/policy.rs`, `commands/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Bitcrimp läuft jetzt auch ohne NVIDIA-AV1-Karte auf NVIDIA (`nvenc`), Intel (`qsv`), AMD (`amf`) sowie per CPU-Software (`libsvtav1`, `libx265`, `libx264`). Ziel-Codec (`AV1`, `HEVC`, `H.264`) und Backend (`Automatisch`, `NVIDIA`, `Intel`, `AMD`, `CPU`) sind frei wählbar — inklusive parallelem FFmpeg-Hardware-Check (`detect_encoders`), dynamischen CRF/CQ-Suchbereichen für VMAF/XPSNR und automatischer CPU-Worker-Begrenzung.
- **Überarbeitete GitHub-Hauptseite (`README.md`):** Modernes Layout mit zentriertem Header, Status-Badges, Hardware-/Codec-Matrix, Mermaid-Pipeline-Diagramm, kompakter Feature-Tabelle und klappbarem Entwickler-Bereich.
- **Fehlgeschlagene Videos aus dem Verlauf neu starten (`db/mod.rs`, `commands/mod.rs`, `lib.rs`, `lib/tauri.ts`, `App.tsx`, `views/HistoryView.tsx`):** Im Verlauf lassen sich fehlgeschlagene Videos jetzt direkt per Klick pro Zeile (`retry_history_entry`) oder gesammelt über „Fehler neu starten“ im Header (`retry_failed_history_entries`) wieder in die Warteschlange einreihen (inkl. Entfernen aus der Merkliste) und bei ruhendem Scheduler automatisch starten.

### Behoben
- **Eingebettete Vorschaubilder (`attached_pic`), Legacy-Container & `libopus` `Non-monotonic DTS` (`media/ffprobe.rs`, `media/staging.rs`, `media/preprocess.rs`, `media/ab_av1.rs`, `media/mod.rs`):** `ffprobe` erfasst nun den echten Videostream-Index (`video_stream_index`) sowie eingebettete Cover (`has_attached_pic`); betroffene Dateien und Legacy-Container (`.wmv`, `.asf`, `.avi`, `.flv`, `.mpg`, `.mpeg`, `.vob`) werden vor `ab-av1` verlustfrei mit `-fflags +genpts` nach MKV bereinigt (inkl. Untertitel-SRT-Fallback), und alle `libopus`-Encodes nutzen `af=aresample=async=1` gegen rückwärts springende Audio-Timestamps.

## [1.0.0] – 2026-12-10

Erstes öffentliches Release mit Windows-NSIS-Installer (`Bitcrimp_1.0.0_x64-setup.exe`), signierten GitHub-Auto-Updates (`latest.json`) und automatischer GitHub-Release-Pipeline.

### Hinzugefügt
- **Release- & Update-Infrastruktur (`src-tauri/tauri.conf.json`, `.github/workflows/release.yml`, `README.md`, `LICENSE`):** Signierter Windows-NSIS-Installer für Version `1.0.0`, hinterlegter Updater-Public-Key für GitHub Releases sowie deutsche Projektdokumentation und Apache-2.0-Lizenz & Haftungsausschluss.
- **Intelligente Stichproben-Beschleunigung (`models/mod.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** Neuer Standardmodus `SearchSpeed::Balanced` (in den Einstellungen wählbar zwischen `Ausgewogen`, `Schnell` und `Gründlich`) verkürzt besonders 4K-Analysen um ca. Faktor 8×–15× über kurze 10s-Stichproben (`--samples 3–5`), gezielten NVENC-CQ-Suchbereich (`18–44`, `--score-tolerance 0.3`) und VMAF-Frame-Subsampling (`n_subsample=4` bei 4K / `2` bei HD).
- **Schutz vor winzigen/defekten Dummy-Dateien (`media/scanner.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`):** Videodateien unter 1 MiB (z. B. 575-Byte-Torrent-Werbedateien) werden beim Ordnerscan automatisch ignoriert (im Scan-Bericht als `Zu klein (< 1 MB)` gezählt) und für bereits eingereihte Jobs beim Start übersprungen statt einen Analyse-Fehler auszulösen.
- **Skalierbarkeit für große Bibliotheken (`db/schema.sql`, `db/mod.rs`, `commands/mod.rs`, `media/scanner.rs`, `scheduler/engine.rs`, `components/PaginationBar.tsx`, `views/QueueView.tsx`, `views/HistoryView.tsx`, `App.tsx`):**
  - Alle blockierenden SQLite- und Dateisystem-Commands auf `async` + `tokio::task::spawn_blocking` umgestellt (kein Blockieren des WebView2-UI-Threads).
  - SMB-Ordnerscan liest Größe/Zeitstempel direkt aus dem `WalkDir`-Verzeichniseintrag (ohne Extra-Netzwerk-Roundtrips), gleicht gegen `load_skip_list_index()` im RAM ab und schreibt per 500er-Batch (`enqueue_jobs_batch` / `add_skip_entries_batch`).
  - Warteschlange, Verlauf und Merkliste rendern per `<PaginationBar />` maximal 100 Zeilen gleichzeitig (mit `useDeferredValue` für verzögerungsfreie Suche).
  - Telemetrie nutzt indexgestütztes `count_pending_jobs()`, und `App.tsx` lädt Daten tab-abhängig sowie gedrosselt (1,5 s Trailing-Throttle).
- **5-Schritte-Live-Ansicht & Voranalyse-Fortschritt im Dashboard (`models/mod.rs`, `media/nas_lock.rs`, `media/safe_replace.rs`, `media/ab_av1.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** Jeder aktive Worker zeigt jetzt eine übersichtliche 5-Schritte-Prozessleiste (`1. Holen` → `2. Analyse` → `3. Kodieren` → `4. Prüfen` → `5. NAS`) mit echtem Phasen-Fortschritt: Live-Byte-Anzeige bei NAS-Kopien, Live-Streaming der `ab-av1 crf-search`-Stichproben (Stichproben-Nummer, CQ, VMAF/XPSNR, geschätzte Ersparnis) sowie Encode- und Verifizierungsstatus.
- **Automatisch schrumpfende Warteschlange & Verlaufs-Tooltips (`db/mod.rs`, `lib.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/HistoryView.tsx`):** Fertig transkodierte und übersprungene Videos werden automatisch aus der Warteschlange entfernt (`prune_finished_queue_jobs` auch beim App-Start), damit jederzeit klar sichtbar bleibt, wie viele Videos noch offen sind. Alle Ergebnisse bleiben dauerhaft im Verlauf (Dashboard-Zähler zählen aus `job_history`), ergänzt um ausführliche Status-, Ersparnis- und CQ/VMAF-Tooltips.
- **Direkt zum Zielordner im Windows Explorer (`commands/mod.rs`, `lib/tauri.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`):** Klickbare Dateipfad-Links und Ordner-Symbole (`reveal_in_explorer`) bei fertigen Videos in Verlauf, Warteschlange und Merkliste öffnen direkt den Windows Explorer im Zielordner und markieren die fertige Datei.
- **Blitz-Ordnerscan & Just-in-Time-Analyse (`db/mod.rs`, `media/scanner.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Große Bibliotheken werden per SQLite-Batch-Transaktion (`enqueue_jobs_batch`) ohne Massen-`ffprobe` in Sekunden eingereiht. Erst wenn ein Worker-Slot frei ist, prüft der Scheduler ausschließlich das nächste Video per `ffprobe` (inkl. Codec-Skip-Check & exaktem 4K-VRAM-Schutz) und reicht das Ergebnis direkt an die Pipeline weiter.
- **Smart-Audio-Modus & Surround-Steuerung (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** Neuer Standardmodus `auto` erkennt Audio-Codec, Kanäle und Bitrate automatisch (Opus/kleines AAC ≤ 128k Stereo 1:1 kopieren, Mono → Opus 64k, Stereo → Opus 112k, 5.1/7.1 wahlweise 1:1 für AVR/Heimkino oder Opus 256k/320k).
- **Automatischer HDR-Farbraum-Erhalt (`media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** `ffprobe` liest nun auch `color_primaries`, `color_transfer` und `color_space` aus; bei HDR10/HLG/BT.2020 werden diese Werte automatisch sauber an 10-Bit NVENC übergeben (`preserveHdrMetadata`, standardmäßig aktiv).
- **Basis- vs. Fortgeschrittenen-Einstellungen & Zweisprachigkeit DE/EN (`lib/i18n.tsx`, `components/Sidebar.tsx`, `views/*.tsx`, `media/mod.rs`):** Einstellungen sind nun übersichtlich in alltägliche Basis-Optionen („Intelligente Automatik“) und ein zugeklapptes Experten-Panel („Für Fortgeschrittene“) unterteilt. Die gesamte Oberfläche, Tooltips, Zahlenformate und Überspring-Meldungen lassen sich per Klick auf Deutsch oder Englisch (`DE` / `EN`) umschalten.
- **Verständliche Überspring-Hinweise & Laien-Erklärungen (`media/mod.rs`, `lib/format.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Statt des rohen englischen `ab-av1`-Textes (`Failed to find a suitable crf`) speichert und zeigt Bitcrimp nun klare deutsche Erklärungen („Kein Fehler – Video wurde zum Schutz übersprungen…“, inkl. geschätzter Ersparnis bzw. Größenzunahme wie `+4,8 % größer`), inklusive Merklisten-Hinweisbox und SD-`.avi`-Beispiel unter „Ablauf & Logik“.
- **Tool-Downloader (`media/tools.rs`, `commands/mod.rs`):** Ein-Klick-Download und -Entpacken der neuesten offiziellen Windows-Builds von `ab-av1` (`alexheretic/ab-av1`) und `ffmpeg`/`ffprobe` (`BtbN/FFmpeg-Builds`) in den lokalen App-Tool-Ordner (`download_tool`).
- **Live-Dashboard (`views/DashboardView.tsx`):** Sekündliche Telemetrie über `bitcrimp://telemetry`, Start/Pause/Nach-aktuellem-Job-stoppen/Sofort-Abbrechen (mit nativem `<dialog>`-Bestätigungsfenster), 4 Kennzahlen-Karten (`tabular-nums`), Hardware-Leiste (GPU-Encode %, VRAM, Temp, CPU, RAM, RAM-Disk, NAS-I/O) und aktive Worker-Slots (`RAM`/`SSD`-Badge, CQ, Qualitätsziel, Schritt, Fortschrittsbalken, FPS, Restzeit).
- **Warteschlange (`views/QueueView.tsx`, `media/scanner.rs`, `db/mod.rs`):** SMB-/UNC-Ordner via nativem Ordnerdialog, Pfad-Eingabe oder Drag & Drop hinzufügen, Live-Fortschrittsanzeige beim Ordnerscan (`bitcrimp://scan-progress` für Ordnersuche und `ffprobe`-Prüfung), Voranalyse- & Transcode-Statusbereich (Anzahl noch zu analysierender Videos + „Alle Fehler neu einreihen“), Scan-Bericht, Filterung, barrierefreie sortierbare Tabelle (`aria-sort`, `Intl.Collator`), Zeilen-Aktionen sowie Mehrfachauswahl (inkl. Shift-Klick) zum Entfernen oder erneuten Versuchen (`remove_queue_jobs`, `retry_queue_jobs`) und „Warteschlange leeren“ (`clear_queue`).
- **Verlauf & Merkliste (`views/HistoryView.tsx`, `components/LogModal.tsx`, `db/mod.rs`):** Durchsuch- und sortierbare Verlaufs-Tabelle mit Status-Badges, Fehler-Log-Modal (`<dialog>`), „Verlauf leeren“ (`clear_history`) sowie Einzel-/Gesamt-Reset der Merkliste.
- **Ablauf & Logik (`views/PipelineView.tsx`, `components/HelpTip.tsx`, `views/SettingsView.tsx`):** Neue Erklär-Ansicht zur vereinfachten Darstellung der Qualitäts-/Ersparnis-Logik (`ab-av1`-Stichproben, Interlacing, RAM-Disk, NVENC-Parameter, Safe-Replace) live gekoppelt an die aktuellen Einstellungen, sowie barrierefreie `?`-Tooltips an allen Einstellungen.
- **Einstellungen, Tool-Manager & GitHub-Updater (`views/SettingsView.tsx`, `App.tsx`):** Sicherheitsbestätigung vor Aktivierung von „Originale ersetzen“, Ordner-Auswahl für Pfade, Temp-Bereinigung, Tool-Status-Tabelle mit Ein-Klick-Download sowie automatischer Start-Update-Check und Ein-Klick-Update über `tauri-plugin-updater` + `relaunch()`.

### Behoben
- **Zuverlässige Live-Restzeit (`Rest:` / `ETA:`) in allen Phasen (`media/ab_av1.rs`, `media/mod.rs`):** `parse_encode_progress_line` parst nun auch `ab-av1`-`eta`-Textformate (`eta 2m 15s`, `eta 45s`, `eta 01:23`, `eta 2 minutes`); `run_encode_cancellable` puffert zuletzt gemeldete FPS/%/ETA-Werte gegen Zeilenflackern, und die Pipeline berechnet per FPS-/Laufzeit-Schätzung sowie Byte-Rate durchgängig Restzeiten für Holen, Analyse, Kodieren (inkl. `predicted_encode_seconds`-Startschätzung) und NAS-Kopie.
- **Echte `ffprobe`-Fehlermeldungen (`media/ffprobe.rs`):** `ffprobe` wird nun mit `-v error` statt `-v quiet` aufgerufen (inkl. Fallback auf Exit-Code, falls `stderr` leer bleibt), sodass Dateifehler wie `File ended prematurely` künftig vollständig angezeigt werden.
- **Warteschlange nach Voranalyse/Abschluss wirklich leeren (`db/mod.rs`, `media/mod.rs`, `scheduler/engine.rs`, `lib.rs`):** `remove_queue_job` schützt aktiv laufende Status (`analyzing`, `copyingBack` usw.) gegen versehentliches Löschen in der UI, weshalb abgeschlossene/übersprungene Jobs nach Worker-Ende nicht aus `queue_jobs` entfernt wurden und als „Voranalyse“ stehen blieben. Neue Worker-Funktion `complete_and_remove_queue_job` löscht sauber nach Buchung in Verlauf/Merkliste, und `prune_finished_queue_jobs` bereinigt vorhandene Alt-Geistereinträge beim App-Start.
- **`ab-av1` 10-Bit Pixelformat (`media/ab_av1.rs`):** `--pix-format yuv420p10le` statt `--enc pix_fmt=p010le` verwendet, da `ab-av1 0.12.0` `-pix_fmt` über `--enc` blockiert und `yuv420p10le` sauber in `av1_nvenc` einspeist.
- **Start-Crash ohne Tokio-Kontext (`commands/mod.rs`, `scheduler/engine.rs`):** `start_scheduler` läuft nun als `async`-Tauri-Command, und `SchedulerEngine::start` nutzt außerhalb einer direkten Tokio-Runtime automatisch `tauri::async_runtime::spawn`.

## [1.1.1] – 2026-12-11 – Phase 3 (Dynamischer Worker-Scheduler, NVML-Monitoring & Graceful Shutdown)

### Hinzugefügt
- **Live-Hardware-Monitor (`scheduler/hardware.rs`):** NVML-Telemetrie (GPU-Name, Encode-Auslastung %, VRAM belegt/gesamt, GPU-Temperatur °C), `sysinfo` (CPU %, RAM) sowie RAM-Disk-Belegung mit automatischem Fallback ohne NVIDIA-GPU.
- **VRAM-Schutz-Policy (`scheduler/policy.rs`):** Dynamische Worker-Begrenzung nach Auflösung (max. 2 parallele Worker bei 4K, bis zu 3–4 bei 1080p/kleiner) inklusive VRAM-Sicherheitsreserve.
- **Dynamischer Worker-Scheduler (`scheduler/engine.rs`):** Asynchroner Worker-Pool mit `Start`, `Pause`, `Nach aktuellem Job stoppen`, sekündlichen Telemetrie-Events (`bitcrimp://telemetry`) und Durchsatz-/Restzeit-Berechnung.
- **Abbrechbare Pipeline & Graceful Shutdown (`media/ab_av1.rs`, `media/mod.rs`, `lib.rs`):** Laufender Live-Fortschrittsparser (`fps`, `%`, `ETA`), sofortiges Beenden laufender `ab-av1`/`ffmpeg`-Prozesse bei Abbruch oder App-Exit, Zurücksetzen unterbrochener Jobs auf `pending` und Aufräumen von Temp-Ordnern.
- **Erweiterte Warteschlangen-Steuerung (`db/mod.rs`, `commands/mod.rs`):** Tauri-Commands für Scheduler-Steuerung, Hardware-Schnappschuss und Warteschlangen-Aktionen (`move_queue_job`, `set_queue_job_priority`, `skip_queue_job`, `retry_queue_job`).

## [1.1.1] – 2026-12-11 – Phase 2 (Rust-Medienkern)

### Hinzugefügt
- **Tool-Manager (`media/tools.rs`):** Auflösung und Versionsprüfung für `ffmpeg`, `ffprobe` und `ab-av1` (konfigurierter Pfad, App-Tool-Ordner oder `PATH`) mit `CREATE_NO_WINDOW` unter Windows.
- **SMB-/UNC-Scanner (`media/scanner.rs`):** Rekursives Durchsuchen von lokalen und Netzwerk-Ordnern (`\\SERVER\Freigabe\...`) inkl. automatischem Überspringen von `VIDEO_TS`/`BDMV`, Namenskollisions-Erkennung, Merklisten-Cache und `ffprobe`-Schnellscan.
- **Analyse & Interlace-Erkennung (`media/ffprobe.rs`, `media/idet.rs`):** Strukturierter JSON-Parser (Auflösung, Codec, FPS, HDR, Ton-/Untertitelspuren) und automatischer `idet`-Scan unter 4K (`bwdif` nur bei echtem Interlacing, 4K+ wird übersprungen).
- **`ab-av1`-Integration (`media/ab_av1.rs`):** `crf-search --stdout-format json` NDJSON-Parser (`sample-encode-done`, `crf-search-done`, `crf-search-error`) mit Abbruch bei zu geringer Ersparnis sowie `encode` (`av1_nvenc`, 10-Bit `p010le`, `uhq`/`hq`, `aq-strength`, `--verify`, `--fail-fast`).
- **NAS-Schutz & RAM-Disk-Manager (`media/nas_lock.rs`, `media/staging.rs`):** Sequenzieller NAS-I/O-Mutex, atomare Speicherplatzprüfung über `GetDiskFreeSpaceExW` mit automatischem SSD-Fallback, sofortiges Löschen der lokalen Quellkopie nach dem Encode und Start-Aufräumen verwaister Temp-Ordner.
- **Dry-Run & Safe-Replace (`media/safe_replace.rs`):** Laufzeit-Toleranzprüfung (max. 3 % / 5 s), Größenschutz, Kopie als `*_tmp_<id>.mkv` aufs NAS mit exaktem Byte-Vergleich vor dem Ersetzen.
- **Datenbank & Tauri-Commands (`db/mod.rs`, `commands/mod.rs`):** Persistenz für Warteschlange, Merkliste und Verlauf/Statistik sowie Commands `check_tools`, `scan_folder`, `probe_video_file`, `remove_queue_job`, `remove_skip_entry`, `clear_skip_list` und `cleanup_temp_files`.

## [0.1.0] – Phase 1 (Projekt-Grundgerüst)

### Hinzugefügt
- **Tauri v2 + Rust-Backend (`bitcrimp_lib`):** Grundstruktur mit `tokio`, `rusqlite` (bundled, WAL-Modus), `nvml-wrapper`, `sysinfo`, `tauri-plugin-dialog`, `tauri-plugin-updater` und `tauri-plugin-process`.
- **SQLite-Schema (`schema.sql`):** Tabellen für `schema_migrations`, `settings`, `queue_jobs`, `job_history`, `skip_list` und `app_stats` inkl. Standardwerten (Testmodus ab Werk aktiv, 4K max. 2 Worker, HD max. 4 Worker, VMAF 95.5, Profile UHQ).
- **Windows-NSIS-Installer & Updater:** Vorkonfiguriert in `src-tauri/tauri.conf.json` (`targets: ["nsis"]`, `createUpdaterArtifacts: true`, GitHub Releases Endpoint). Vor dem ersten signierten Release muss der öffentliche Signatur-Key (`tauri signer generate`) in `plugins.updater.pubkey` eingetragen werden.
- **GitHub-Actions-Release-Workflow (`.github/workflows/release.yml`):** Automatischer Build und Release-Upload von NSIS-Setup (`.exe`), Signaturdatei und `latest.json` bei jedem `v*`-Tag.
- **Frontend-Grundgerüst:** React 19 + TypeScript + Tailwind CSS v4 mit Windows-11-Workstation-Theme (Light/Dark automatisch über `color-scheme` & `light-dark()`, Stahlblau-Akzent, `tabular-nums`, schmale Seitenleiste mit Dashboard, Warteschlange, Verlauf & Merkliste sowie funktionsfähiger Einstellungs-Speicherung in SQLite).
