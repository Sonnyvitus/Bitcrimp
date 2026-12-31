use crate::models::AppLanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangelogSectionType {
    Added,
    Fixed,
    Changed,
}

#[derive(Debug, Clone, Copy)]
pub struct LocalizedText {
    pub de: &'static str,
    pub en: &'static str,
}

impl LocalizedText {
    pub const fn new(de: &'static str, en: &'static str) -> Self {
        Self { de, en }
    }

    pub fn get(self, lang: AppLanguage) -> &'static str {
        match lang {
            AppLanguage::De => self.de,
            AppLanguage::En => self.en,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChangelogSection {
    pub section_type: ChangelogSectionType,
    pub items: &'static [LocalizedText],
}

#[derive(Debug, Clone, Copy)]
pub struct ChangelogRelease {
    pub version: &'static str,
    pub date: &'static str,
    pub is_preview: bool,
    pub summary: LocalizedText,
    pub sections: &'static [ChangelogSection],
}

pub const APP_CHANGELOG: &[ChangelogRelease] = &[
    ChangelogRelease {
        version: "1.7.5",
        date: "2026-12-31",
        is_preview: false,
        summary: LocalizedText::new(
            "„Im Explorer anzeigen“ führt jetzt auch bei sehr langen Pfaden direkt zum Video.",
            "\"Reveal in Explorer\" now takes you to the video, even when its path is very long.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[
                LocalizedText::new(
                    "Im Explorer anzeigen: Bei Videos mit sehr langem Pfad (ab 260 Zeichen) ging nur die Startseite des Explorers auf. Jetzt öffnet sich der richtige Ordner und das Video ist markiert.",
                    "Reveal in Explorer: for videos with a very long path (260 characters or more), only the Explorer start page opened. Now the right folder opens and the video is selected.",
                ),
                LocalizedText::new(
                    "Ordner mit einem Komma im Namen öffnen sich jetzt ebenfalls zuverlässig.",
                    "Folders with a comma in the name now open reliably as well.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.7.4",
        date: "2026-12-31",
        is_preview: false,
        summary: LocalizedText::new(
            "AV1 auf NVIDIA-Karten kodiert rund 2,5-mal so schnell, bei praktisch gleicher Qualität und Dateigröße.",
            "AV1 encoding on NVIDIA cards is about 2.5 times as fast, with practically the same quality and file size.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[
                LocalizedText::new(
                    "Viel schnelleres AV1 (NVIDIA, Profil UHQ): Im Test mit 4 echten Videos auf einer RTX 5080 stieg das Tempo bei 4K von 63 auf 156 Bilder pro Sekunde und bei 1080p von 252 auf 627. Beim gleichen Qualitätsziel waren die Dateien zwischen 3 % kleiner und 3 % größer.",
                    "Much faster AV1 (NVIDIA, UHQ profile): in a test with 4 real videos on an RTX 5080, 4K went from 63 to 156 frames per second and 1080p from 252 to 627. At the same quality target, files were between 3% smaller and 3% larger.",
                ),
                LocalizedText::new(
                    "Auch das Profil HQ (NVIDIA, AV1) kodiert jetzt in einem Durchlauf und bleibt damit die schnellere Wahl.",
                    "The HQ profile (NVIDIA, AV1) now also encodes in a single pass, so it stays the faster choice.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.7.3",
        date: "2026-12-22",
        is_preview: false,
        summary: LocalizedText::new(
            "Unvollständige Videos werden in Sekunden erkannt, und Dateien, die es nicht mehr gibt, zählen nicht mehr als Fehler.",
            "Incomplete videos are recognized within seconds, and files that are already gone no longer show up as errors.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Abgebrochene Downloads: Vor dem Kodieren prüft Bitcrimp jetzt einige Stellen der Datei. Fehlen große Stücke, bricht es sofort mit einer klaren Meldung ab, statt erst nach vielen Minuten zu scheitern.",
                        "Incomplete downloads: before encoding, Bitcrimp now checks a few spots in the file. If large pieces are missing, it stops right away and says so, instead of failing after many minutes.",
                    ),
                    LocalizedText::new(
                        "Sind die Bilddaten beschädigt, steht das jetzt verständlich im Verlauf. Die technischen Details stehen darunter.",
                        "If the picture data cannot be read, the history now says so in plain words. The technical details are below.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Videos, die nach dem Einreihen gelöscht oder umbenannt wurden, verlassen die Warteschlange jetzt still. Bisher standen sie als Fehler im Verlauf.",
                        "Videos that were deleted or renamed after being queued now leave the queue quietly. They used to be listed as failed.",
                    ),
                    LocalizedText::new(
                        "Ist neben dem Ton auch das Bild beschädigt, kodiert Bitcrimp das Video nicht mehr sinnlos ein zweites Mal.",
                        "If the picture is damaged as well as the sound, Bitcrimp no longer encodes the video a second time.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.7.2",
        date: "2026-12-22",
        is_preview: false,
        summary: LocalizedText::new(
            "Videos werden spürbar schneller fertig, und auf die SSD wird viel weniger geschrieben, bei gleicher Qualität.",
            "Videos finish noticeably faster and far less is written to the SSD, with the same quality.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[
                LocalizedText::new(
                    "Die Qualitätssuche ist schneller: Die Grafikkarte kodiert schon die nächste Probe, während die aktuelle gemessen wird, dekodiert die Bilder für die Messung (NVIDIA), und es sind weniger Versuche nötig. Im Test mit 5 echten Videos 40 % weniger Zeit bei exakt gleichen Einstellungen.",
                    "The quality search is faster: the graphics card already encodes the next sample while the current one is measured, decodes the frames for the measurement (NVIDIA), and fewer attempts are needed. In a test with 5 real videos it took 40% less time and picked exactly the same settings.",
                ),
                LocalizedText::new(
                    "Filmkorn wird an bis zu vier Stellen gleichzeitig gemessen. Im Test dauerte das weniger als halb so lang, bei gleichem Korn.",
                    "Film grain is measured at up to four spots at the same time. In the test this took less than half the time, with the same grain.",
                ),
                LocalizedText::new(
                    "Weniger Schreiblast für die SSD: Die großen Ausschnitte für die Korn-Messung bleiben im Arbeitsspeicher. Nur wenn er knapp ist, landen sie auf dem Laufwerk.",
                    "Less written to the SSD: the large clips for measuring film grain now stay in memory. They only go to the drive if memory is low.",
                ),
                LocalizedText::new(
                    "Ist ein Video schon zu groß, bevor es das Qualitätsziel erreicht, endet die Suche sofort. Mehr Qualität würde es nur größer machen.",
                    "If a video is already too large before it reaches the quality target, the search ends right away. More quality would only make it larger.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.7.1",
        date: "2026-12-22",
        is_preview: false,
        summary: LocalizedText::new(
            "Das gewohnte Aussehen ist zurück. Kleinere Dateien, Szenen-Schutz und alle Korrekturen aus 1.7.0 bleiben.",
            "The familiar look is back. The smaller files, the protection for weak scenes and all fixes from 1.7.0 stay.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[
                LocalizedText::new(
                    "Das schwarz-grüne Design aus 1.7.0 ist wieder weg. Alle Seiten sehen aus und funktionieren wie in 1.6.3.",
                    "The black and green redesign from 1.7.0 is gone. All pages look and work as they did in 1.6.3.",
                ),
                LocalizedText::new(
                    "Aus 1.7.0 bleiben: feinere Qualitätsstufen, Schutz für schwache Szenen und die Korrekturen für hineingezogene Dateien, neue Versuche, ungespeicherte Optionen und Disc-Ordner.",
                    "Kept from 1.7.0: finer quality steps, protection for weak scenes, and the fixes for dropped files, retries, unsaved settings and disc folders.",
                ),
                LocalizedText::new(
                    "Steht in einem Zahlenfeld der Einstellungen keine gültige Zahl, bricht das Speichern mit einem Hinweis ab.",
                    "If a settings field does not contain a valid number, saving now stops with a message.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.7.0",
        date: "2026-12-22",
        is_preview: false,
        summary: LocalizedText::new(
            "Komplett neues Aussehen, etwas kleinere Dateien bei gleichem Qualitätsziel und Schutz für einzelne schwache Szenen.",
            "A completely new look, slightly smaller files at the same quality target, and protection for single weak scenes.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Neues Design in Schwarz mit Hellgrün, dazu ein passender heller Modus. Alle Seiten sind neu aufgebaut.",
                        "New design in black with bright green, plus a matching light mode. Every page was rebuilt.",
                    ),
                    LocalizedText::new(
                        "Die Übersicht zeigt, was läuft, was als Nächstes kommt, was zuletzt fertig wurde und wie viel Platz Du je Tag, Woche oder Monat sparst.",
                        "The overview shows what is running, what comes next, what was finished last, and how much space you save per day, week or month.",
                    ),
                    LocalizedText::new(
                        "Feinere Qualitätsstufen bei „Ausgewogen“ und „Gründlich“, zum Beispiel CQ 31,5. Im Test mit 12 Videos wurden die Dateien im Schnitt 3 bis 4 % kleiner und erreichten trotzdem das Qualitätsziel.",
                        "Finer quality steps with \"Balanced\" and \"Thorough\", for example CQ 31.5. In a test with 12 videos, files were 3 to 4% smaller on average and still met the quality target.",
                    ),
                    LocalizedText::new(
                        "Schwache Szenen schützen: Fällt eine einzelne Szene weit unter das Ziel, wird das Video etwas besser kodiert. Ab Werk an, in den Optionen abschaltbar.",
                        "Protect weak scenes: if a single scene drops far below the target, the video is encoded at a slightly higher quality. On by default, can be turned off in the settings.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Optionen: eine Zeile je Einstellung mit kurzer Erklärung. Unten erscheint eine Leiste mit „Speichern“ und „Verwerfen“, sobald Du etwas änderst.",
                        "Settings: one line per option with a short explanation. A bar with \"Save\" and \"Discard\" appears at the bottom once you change something.",
                    ),
                    LocalizedText::new(
                        "Der Ablauf erklärt in sechs kurzen Schritten, was mit einem Video passiert, mit Deinen Einstellungen.",
                        "The workflow page explains in six short steps what happens to a video, using your settings.",
                    ),
                    LocalizedText::new(
                        "Karten und Tabellen passen sich der Fensterbreite an. Texte und Dialoge sind kürzer und einfacher.",
                        "Cards and tables adapt to the window width. Texts and dialogs are shorter and simpler.",
                    ),
                    LocalizedText::new(
                        "Beim kleinen Ton-Modus steht jetzt dabei, dass aus 5.1 und 7.1 Stereo wird.",
                        "The small audio mode now says that 5.1 and 7.1 are turned into stereo.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Ein einzelnes hineingezogenes Video hat den ganzen Ordner eingereiht. Jetzt kommt nur dieses Video in die Liste.",
                        "Dragging a single video into the window queued its whole folder. Now only that video is added.",
                    ),
                    LocalizedText::new(
                        "Der Ersetzen-Modus war grün, obwohl er Originale löscht. Er ist jetzt orange markiert.",
                        "Replace mode was shown in green although it deletes originals. It is now marked in orange.",
                    ),
                    LocalizedText::new(
                        "„Noch einmal versuchen“ hat auch die ganze Liste gestartet. Warten noch andere Videos, kommt das Video jetzt nur in die Liste.",
                        "\"Try again\" also started the whole queue. If other videos are waiting, the video is now only added to the queue.",
                    ),
                    LocalizedText::new(
                        "Ungespeicherte Optionen gingen beim Sprachwechsel verloren. Neue Seiten beginnen jetzt immer oben.",
                        "Unsaved settings were lost when switching the language. New pages now always start at the top.",
                    ),
                    LocalizedText::new(
                        "Dateien tief in einem DVD- oder Blu-ray-Ordner wurden nicht als Teil der Disc erkannt. Sie bleiben jetzt immer unberührt.",
                        "Files deep inside a DVD or Blu-ray folder were not recognized as part of a disc. They are now always left alone.",
                    ),
                    LocalizedText::new(
                        "Falsche Zahlen in den Optionen wurden still ignoriert. Jetzt weist Bitcrimp darauf hin.",
                        "Wrong numbers in the settings were silently ignored. Bitcrimp now points them out.",
                    ),
                    LocalizedText::new(
                        "In den Optionen standen 6 bis 8 Stichproben, richtig sind 3 bis 8.",
                        "The settings said 6 to 8 samples, the correct number is 3 to 8.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.6.3",
        date: "2026-12-22",
        is_preview: false,
        summary: LocalizedText::new(
            "Sicherheits-Update: Originale werden viel strenger geprüft ersetzt, und die Qualität wird genauer gemessen.",
            "A safety release: replacing originals is now much stricter, and quality is measured more accurately.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Bricht das Ersetzen mittendrin ab (PC oder Netzwerk aus), findet Bitcrimp das Original wieder und gibt ihm seinen Namen zurück.",
                        "If replacing is interrupted (PC or network down), Bitcrimp finds the original and gives it back its name.",
                    ),
                    LocalizedText::new(
                        "Vor dem Ersetzen prüft Bitcrimp, ob das neue Video wirklich bis zum Ende der Quelle reicht und alle Tonspuren hat.",
                        "Before replacing, Bitcrimp checks that the new video really reaches the end of the source and has all audio tracks.",
                    ),
                    LocalizedText::new(
                        "Videos mit Dolby Vision werden übersprungen, weil es beim Kodieren verloren ginge.",
                        "Dolby Vision videos are skipped, because it would be lost when encoding.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Das Original wird erst gelöscht, wenn die neue Datei unter ihrem endgültigen Namen liegt und die richtige Größe hat.",
                        "The original is deleted only after the new file is in place under its final name and has the right size.",
                    ),
                    LocalizedText::new(
                        "„Byte-Vergleich“ heißt jetzt „Größenvergleich“, denn verglichen wird die Größe, nicht der Inhalt. Das Qualitätsmodell steht richtig als VMAF v0.6.1 da.",
                        "“Byte check” is now called “size check”, because sizes are compared, not contents. The quality model is shown correctly as VMAF v0.6.1.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Aus „Film.mp4“ wurde „Film.mkv“, auch wenn dort inzwischen ein anderer Film lag. Jetzt bleiben beide Dateien erhalten. Auch der Testmodus überschreibt nichts mehr.",
                        "“Movie.mp4” became “Movie.mkv” even if a different movie had been added there. Both files are now kept. Dry-Run no longer overwrites anything either.",
                    ),
                    LocalizedText::new(
                        "Tauscht ein anderes Programm die Quelle während des Kodierens aus, bleibt die neue Fassung erhalten.",
                        "If another program swaps the source while encoding, the new version is kept.",
                    ),
                    LocalizedText::new(
                        "Lesefehler auf Netzlaufwerken blieben manchmal unbemerkt und machten das Video etwas kürzer. Sie werden jetzt erkannt.",
                        "Read errors on network drives could go unnoticed and make the video slightly shorter. They are now detected.",
                    ),
                    LocalizedText::new(
                        "„Temp-Ordner aufräumen“ löscht keine Ordner laufender Jobs mehr.",
                        "Cleaning up temp folders no longer deletes the folders of running jobs.",
                    ),
                    LocalizedText::new(
                        "In MKV eingebettete Untertitel-Schriften bleiben erhalten. Filmkorn wird bei diesen Dateien übersprungen.",
                        "Subtitle fonts embedded in MKV files are kept. Film grain is skipped for these files.",
                    ),
                    LocalizedText::new(
                        "Qualität wurde bei „Ausgewogen“, bei „Schnell“ (4K) und bei Hochkant-Videos zu gut gemessen. Dateien können etwas größer werden, treffen dafür das Qualitätsziel.",
                        "Quality was measured too high for “Balanced”, “Fast” (4K) and portrait videos. Files may turn out slightly larger, but now meet the quality target.",
                    ),
                    LocalizedText::new(
                        "Ein einzelnes fehlendes Bild verdirbt die Qualitätsmessung nicht mehr.",
                        "A single missing frame no longer ruins the quality score.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.6.2",
        date: "2026-12-20",
        is_preview: false,
        summary: LocalizedText::new(
            "Kaputte Videodateien werden jetzt als solche gemeldet und lassen sich auf Wunsch automatisch löschen.",
            "Broken video files are now reported as such and can optionally be deleted automatically.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Added,
            items: &[
                LocalizedText::new(
                    "Neu (standardmäßig aus): „Defekte, unlesbare Videos endgültig löschen“ unter Betriebsmodus & Datensicherheit. Gelöscht wird nur, wenn ffprobe und ffmpeg bei einer frischen Prüfung beide scheitern, nie bei Laufwerksfehlern, bei Dateien jünger als 24 Stunden oder im Testmodus.",
                    "New (off by default): “Permanently delete corrupt, unreadable videos” under Operation Mode & Data Safety. Only deletes when ffprobe and ffmpeg both fail a fresh check, never on drive errors, files younger than 24 hours, or in Dry-Run mode.",
                ),
                LocalizedText::new(
                    "Jede Löschung steht mit Pfad und Grund im Verlauf („Defekt – gelöscht“). Auf NAS-Freigaben gibt es keinen Papierkorb.",
                    "Every deletion is logged in the history with path and reason (“Corrupt – deleted”). Network shares have no recycle bin.",
                ),
            ],
        },
        ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[
                LocalizedText::new(
                    "Unlesbare Dateien (z. B. „moov atom not found“, kaputter MKV-Kopf, abgeschnittene Datei) heißen jetzt „Defekte Videodatei“ statt „Interner Fehler“. Laufwerks- und Zugriffsfehler bleiben davon getrennt.",
                    "Unreadable files (e.g. “moov atom not found”, broken MKV header, truncated file) are now shown as “Corrupt video file” instead of “Internal error”. Drive and access errors stay separate.",
                ),
                LocalizedText::new(
                    "Besteht der Dateianfang nur aus Nullbytes, weist die Meldung auf einen abgebrochenen Download oder eine unvollständige Kopie hin.",
                    "If the file starts with nothing but zero bytes, the message points to an aborted download or an incomplete copy.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.6.1",
        date: "2026-12-20",
        is_preview: false,
        summary: LocalizedText::new(
            "Weniger Fehler bei alten und beschädigten Videos, egal bei welchem Codec oder Container.",
            "Fewer failures with old and damaged videos, whatever the codec or container.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[
                LocalizedText::new(
                    "Kein Abbruch mehr mit „Non-monotonic DTS“: Einzelne Bilder mit kaputtem Zeitstempel werden verworfen, alle anderen bleiben.",
                    "No more “Non-monotonic DTS” aborts: single frames with broken timestamps are dropped, all others are kept.",
                ),
                LocalizedText::new(
                    "Ton-Reparatur erkennt jetzt jeden Ton-Decoder-Fehler und übersteht Ton, der mitten im Film ein anderes Format vortäuscht.",
                    "Audio repair now catches every audio decoder error and copes with audio that fakes a format change mid-file.",
                ),
                LocalizedText::new(
                    "Unsinnige Laufzeitangaben (z. B. 122 Stunden) lassen die Prüfung nicht mehr scheitern; überlange Tonspuren werden auf die Bildlänge gekürzt.",
                    "Bogus durations (e.g. 122 hours) no longer fail the check; overlong audio tracks are cut to the video length.",
                ),
                LocalizedText::new(
                    "Tipp: Verlauf & Statistik → „Fehler neu starten“ versucht die bisher gescheiterten Videos erneut.",
                    "Tip: History & Stats → “Retry Failed” tries the previously failed videos again.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.6.0",
        date: "2026-12-20",
        is_preview: false,
        summary: LocalizedText::new(
            "Verlauf & Statistik neu: anklickbare Zähler, ganzer Verlauf, zwei getrennte Platz-Zähler. Filmkorn genauer gemessen.",
            "History & Stats reworked: clickable counters, full history, two separate space counters. Film grain measured more precisely.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Die Zähler „Ersetzt“, „Testmodus“, „Übersprungen“ und „Fehler“ sind anklickbar und zeigen sofort die passenden Videos.",
                        "The counters “Replaced”, “Dry-Run”, “Skipped” and “Failed” are clickable and show the matching videos right away.",
                    ),
                    LocalizedText::new(
                        "Der ganze Verlauf lässt sich durchblättern (bisher nur die letzten 300 Einträge), wahlweise nur seit Programmstart.",
                        "The whole history can be browsed (before: only the last 300 entries), optionally only since the app started.",
                    ),
                    LocalizedText::new(
                        "Zwei Platz-Zähler, getrennt leerbar: eingespart seit Programmstart und seit Installation.",
                        "Two space counters that can be reset separately: saved since app start and since installation.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Filmkorn: Messung an 2–8 Stellen statt an 2, nach Szenenlänge gewichtet, ohne Vor- und Abspann.",
                        "Film grain: measured at 2–8 points instead of 2, weighted by scene length, skipping intro and credits.",
                    ),
                    LocalizedText::new(
                        "Filmkorn: kein Korn bei sehr kleiner Auflösung oder stark komprimierten Quellen (z. B. alte Xvid-Rips), dort wäre es nur Kompressionsrauschen.",
                        "Film grain: no grain for very small resolutions or heavily compressed sources (e.g. old Xvid rips), where it would only be compression noise.",
                    ),
                    LocalizedText::new(
                        "Merkliste: Knöpfe heißen jetzt „Merkliste leeren“ und „Entfernen“.",
                        "Skip list: buttons are now called “Clear Skip List” and “Remove”.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Die Zähler im Verlauf zählten nur die letzten 300 Einträge.",
                        "The history counters only counted the last 300 entries.",
                    ),
                    LocalizedText::new(
                        "Bei leerem Filter- oder Suchergebnis stand fälschlich „Noch keine Verlaufseinträge vorhanden“.",
                        "An empty filter or search result wrongly said “No history entries yet”.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.12",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Neuer Schalter „Filmkorn wiederherstellen“: Haut und feine Strukturen sehen fast wie im Original aus.",
            "New option “Restore film grain”: skin and fine textures look almost like the original.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Added,
            items: &[LocalizedText::new(
                "Filmkorn wiederherstellen (Einstellungen, standardmäßig aus): Nach dem Encode misst Bitcrimp das fehlende Korn an zwei kurzen Ausschnitten und trägt es als AV1-Korn-Beschreibung ein (nur Helligkeit, ca. +1–2 % Größe). Nicht bei HDR- und Halbbild-Videos. Lädt beim Einschalten einmalig das Werkzeug grav1synth.",
                "Restore film grain (settings, off by default): after encoding, Bitcrimp measures the missing grain on two short excerpts and writes it as AV1 film grain parameters (luma only, approx. +1–2% size). Not for HDR or interlaced videos. Downloads the grav1synth tool once when enabled.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.5.11",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Encodes zeigen die Farben wie das Original: Haut wirkt nicht mehr blasser.",
            "Encodes show colours like the original: skin no longer looks paler.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[LocalizedText::new(
                "Blassere Farben: Jedes Encode bekommt eine vollständige Farbangabe (von der Quelle, sonst HD BT.709, SD BT.601). Bisher rechnete der Player AV1 ohne Angabe anders um als das Original. Die Bilddaten bleiben unverändert.",
                "Paler colours: every encode now gets complete colour tags (from the source, otherwise HD BT.709, SD BT.601). Before, players converted untagged AV1 differently from the original. Picture data stays unchanged.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.5.10",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Lange Dateinamen und Pfade bleiben in ihrer Spalte, auch bei kleinem Fenster.",
            "Long file names and paths stay inside their column, even in a small window.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[LocalizedText::new(
                "Überlappende Dateinamen bei kleinem Fenster: Namen brechen notfalls im Wort um, die zweite Zeile zeigt nur den Ordner und wird an der Spaltenkante abgeschnitten (voller Pfad im Tooltip).",
                "Overlapping file names in a small window: names now wrap inside words if needed, the second line shows only the folder and is clipped at the column edge (full path in the tooltip).",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.5.9",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Neuer Standard für das Qualitätsziel: VMAF 95 statt 95,5.",
            "New default quality target: VMAF 95 instead of 95.5.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[LocalizedText::new(
                "VMAF-Ziel 95 als Standard (wie ab-av1): rund 9 % kleinere Dateien, praktisch kein sichtbarer Unterschied. Bestehende Einstellungen bleiben.",
                "VMAF target 95 as default (like ab-av1): about 9% smaller files, practically no visible difference. Existing settings are kept.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.5.8",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Der Ton wird nie größer als im Original, die Vorhersage rechnet ihn wie das echte Encode.",
            "Audio never gets bigger than the original, and the prediction calculates it like the real encode.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Ton-Automatik: Opus bekommt nie mehr Bitrate als das Original (WMA 64k → Opus 64k statt 112k, Mono 32k → 32k). MP3 bis 128k wird verlustfrei kopiert.",
                    "Audio auto mode: Opus never gets more bitrate than the original (WMA 64k → Opus 64k instead of 112k, mono 32k → 32k). MP3 up to 128k is copied losslessly.",
                ), LocalizedText::new(
                    "Puffer für Grenzfälle: Vorab übersprungen wird erst 10 Prozentpunkte unter der Mindest-Ersparnis. Knappe Fälle werden kodiert, danach entscheidet die exakte Größenprüfung.",
                    "Margin for borderline cases: skipping before encoding now needs a prediction 10 points below the minimum savings. Close cases are encoded and the exact size check decides afterwards.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[LocalizedText::new(
                    "Die Vorhersage „wäre größer“ schätzte den Ton mit eigener Regel (Mono immer 112k) und lag bei kleinen Videos 10–14 % zu hoch. Jetzt gilt dieselbe Regel wie beim Encode.",
                    "The 'would be larger' prediction estimated audio with its own rule (mono always 112k) and was 10–14% too high for small videos. It now uses the same rule as the encode.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.7",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Alte SD-Videos werden fair bewertet und verlieren keine Bilder mehr.",
            "Old SD videos are rated fairly and no longer lose frames.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Bei Dateien mit falsch gemeldeter Bildrate (alte WMV/ASF) verwarf ffmpeg im fertigen Video Bilder (bis 3 %). Jetzt wird jedes Bild 1:1 übernommen.",
                        "For files with a wrongly reported frame rate (old WMV/ASF), ffmpeg dropped frames in the final video (up to 3%). Every frame is now kept 1:1.",
                    ),
                    LocalizedText::new(
                        "Dieselbe Ursache verschob in der Voranalyse Encode und Original (VMAF um 15), solche Videos galten fälschlich als „VMAF unerreichbar“.",
                        "The same cause misaligned encode and original in the pre-analysis (VMAF around 15), so such videos were wrongly marked 'VMAF unreachable'.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "VMAF rechnet nur noch höchstens 1,5-fach hoch (720p → 1080p). SD-Videos werden in echter Größe gemessen, statt dass vergrößerte Blöcke alter Quellen jede Ersparnis verhindern.",
                    "VMAF now upscales by at most 1.5x (720p → 1080p). SD videos are measured at their real size instead of magnified source blocking preventing any savings.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.6",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Fehlende Schreibrechte im Ordner werden vor dem Kodieren erkannt.",
            "Missing write permission in the folder is detected before encoding.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[LocalizedText::new(
                "Vor dem Kodieren prüft Bitcrimp, ob es im Ordner der Quelldatei schreiben darf, und nennt sonst den betroffenen Ordner, statt nach dem Encoding mit „Zugriff verweigert“ zu scheitern.",
                "Before encoding, Bitcrimp checks write access to the source folder and names the folder otherwise, instead of failing with 'access denied' after encoding.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.5.5",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Updates installieren sich wieder zuverlässig, auch wenn gerade Encodes laufen.",
            "Updates install reliably again, even while encodes are running.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[LocalizedText::new(
                    "Der Installer beendete sich beim Auto-Update oft selbst mit (taskkill /T), dann war Bitcrimp zu, aber nicht aktualisiert. Er wartet jetzt bis zu 60 s auf das Beenden von Bitcrimp.",
                    "The installer often killed itself during auto-update (taskkill /T), leaving Bitcrimp closed but not updated. It now waits up to 60 s for Bitcrimp to exit.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Alte Update-Installer werden aus dem Temp-Ordner gelöscht.",
                    "Old update installers are removed from the temp folder.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.4",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "ffmpeg und ab-av1 aktualisieren sich beim Start von selbst, die Update-Prüfung erkennt neue ffmpeg-Builds zuverlässig, und VMAF bewertet kleine Videos jetzt realistisch.",
            "ffmpeg and ab-av1 update themselves at startup, the update check reliably detects new ffmpeg builds, and VMAF now rates small videos realistically.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[LocalizedText::new(
                    "Automatisches Tool-Update beim Start (nur ohne laufende Jobs), mit Hinweis oben im Fenster.",
                    "Automatic tool update at startup (only while no job is running), with a notice at the top of the window.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "ffmpeg-Update-Prüfung erkennt jetzt neue Builds derselben Version (Build-Datum + GitHub-Abgleich) und zeigt das Build-Datum an.",
                    "The ffmpeg update check now detects new builds of the same version (build date + GitHub comparison) and shows the build date.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "VMAF war bei kleinen Videos zu nachsichtig (fast immer ~99). Videos unter 1728×972 werden für die Messung jetzt auf 1080p hochgerechnet; 1080p und 4K unverändert.",
                        "VMAF was too lenient for small videos (almost always ~99). Videos below 1728×972 are now upscaled to 1080p for measurement; 1080p and 4K unchanged.",
                    ),
                    LocalizedText::new(
                        "RAM-Voranalyse und SSD-Weg (ab-av1) messen VMAF jetzt identisch (Modell v0.6.1, gleiche Hochrechnung).",
                        "RAM pre-analysis and SSD path (ab-av1) now measure VMAF identically (model v0.6.1, same upscaling).",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.3",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "MPEG-Videos werden wieder komplett im RAM analysiert, die Warteschlange zeigt laufende Transcodes richtig an, und die Live-Anzeige ist flüssiger.",
            "MPEG videos are analysed fully in RAM again, the queue shows running transcodes correctly, and the live display is smoother.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "MPEG-Dateien (.mpg) wichen bei der Voranalyse still auf die SSD aus, weil der Probenschnitt an fehlenden Zeitstempeln scheiterte. Behoben.",
                        "MPEG files (.mpg) silently fell back to the SSD during pre-analysis because sample cutting failed on missing timestamps. Fixed.",
                    ),
                    LocalizedText::new(
                        "„Im Transcode“ in der Warteschlange zeigte immer 0. Zähler und Status nutzen jetzt den Live-Status der laufenden Jobs.",
                        "'Transcoding' in the queue always showed 0. Counters and status badges now use the live state of running jobs.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Flüssigere Live-Anzeige: Fortschritt und Restzeit 4× pro Sekunde bei laufenden Jobs; Hardware-Werte weiter nur 1× pro Sekunde (kaum Mehrlast).",
                        "Smoother live display: progress and ETA 4× per second while jobs run; hardware metrics still sampled once per second (negligible extra load).",
                    ),
                    LocalizedText::new(
                        "Warnungen (z. B. Ausweichen auf die SSD) werden jetzt in bitcrimp.log neben bitcrimp.db protokolliert.",
                        "Warnings (e.g. falling back to the SSD) are now logged to bitcrimp.log next to bitcrimp.db.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.5.2",
        date: "2026-12-19",
        is_preview: false,
        summary: LocalizedText::new(
            "Viel mehr Platzersparnis: Ein Messfehler bei der VMAF-Prüfung ließ viele Videos fälschlich als „Qualitätsziel unerreichbar“ durchfallen. Außerdem repariert Bitcrimp kaputten Ton in alten AVI-Dateien selbst.",
            "Much bigger savings: a VMAF measurement bug made many videos wrongly fail as 'quality target unreachable'. Bitcrimp now also repairs broken audio in old AVI files by itself.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[
                LocalizedText::new(
                    "Falsches „VMAF-Ziel unerreichbar“: Encode und Original werden jetzt bildgenau gepaart. Vorher verglich die Messung bei manchen Proben versetzte Bilder, sodass Videos selbst bei CQ 14–18 durchfielen oder unnötig groß kodiert wurden.",
                    "False 'VMAF target unreachable': encode and source frames are now paired exactly. Previously some samples compared shifted frames, so videos failed even at CQ 14–18 or were encoded needlessly large.",
                ),
                LocalizedText::new(
                    "Kaputter Ton in alten AVI-Dateien (mp3/ac3 „Header missing“): Automatischer zweiter Versuch, bei dem der Ton fehlertolerant gelesen und verlustfrei zwischengespeichert wird.",
                    "Broken audio in old AVI files (mp3/ac3 'Header missing'): automatic second attempt that decodes the audio tolerantly and stores it losslessly in between.",
                ),
                LocalizedText::new(
                    "Nach dem Einreihen gelöschte oder umbenannte Dateien verschwinden still aus der Warteschlange, statt als „Fehlgeschlagen“ im Verlauf zu landen.",
                    "Files deleted or renamed after queueing are now silently removed from the queue instead of showing up as 'Failed' in the history.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.5.1",
        date: "2026-12-15",
        is_preview: false,
        summary: LocalizedText::new(
            "Falscher Alarm „Defekte Videodatei“ bei umbenannten MP4-Dateien behoben: Bitcrimp erkennt jetzt den echten Container statt nur der Dateiendung.",
            "Fixed false 'Corrupt video file' errors for renamed MP4 files: Bitcrimp now detects the real container instead of relying on the file extension.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[
                LocalizedText::new(
                    "MP4-Dateien mit .mkv-Endung: Werden jetzt anhand des echten Formats erkannt und beim Einlesen in den RAM verlustfrei nach Matroska umgepackt, statt fälschlich als defekt gemeldet zu werden.",
                    "MP4 files with a .mkv extension: now detected by their real format and losslessly remuxed to Matroska while loading into RAM, instead of being wrongly reported as corrupt.",
                ),
                LocalizedText::new(
                    "Zusätzliche Sicherheitsprüfung: Das Matroska-Format wird nur noch erzwungen, wenn die Datei tatsächlich mit einem Matroska-Header beginnt.",
                    "Extra safety check: the Matroska input format is only forced when the file actually starts with a Matroska header.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.5.0",
        date: "2026-12-15",
        is_preview: false,
        summary: LocalizedText::new(
            "Dauerhafte, intelligente Ordner-Überwachung direkt in der Warteschlange: erkennt zuverlässig neue, noch nicht verarbeitete Videos und schont NAS sowie laufende Downloads.",
            "Permanent, smart folder watching right in the Queue: reliably detects new, unprocessed videos while protecting your NAS and active downloads.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Added,
            items: &[
                LocalizedText::new(
                    "Überwachte Ordner in der Warteschlange: Lokale Ordner und NAS-/SMB-Freigaben dauerhaft eintragen, einzeln aktivieren/pausieren und im wählbaren Intervall (5 / 15 / 30 / 60 Min.), beim Start oder per „Jetzt prüfen“ überwachen.",
                    "Watched folders in Queue: permanently add local or NAS/SMB folders, toggle each folder individually, and scan automatically on a schedule (5 / 15 / 30 / 60 min), on startup, or on demand.",
                ),
                LocalizedText::new(
                    "Intelligenter Abgleich & Schreibschutz: Bereits verarbeitete Videos (auch Testmodus-Originale und erzeugte Ausgabedateien), Merklisten-Einträge und frisch geschriebene Dateien (< 30 s Ruhezeit) werden automatisch übersprungen.",
                    "Smart deduplication & write protection: already processed videos (including dry-run originals and generated outputs), skip-list items, and freshly modified files (< 30 s settle time) are skipped automatically.",
                ),
                LocalizedText::new(
                    "Optionaler Auto-Start: Neue Videos landen standardmäßig sicher in der Warteschlange; auf Wunsch startet der Schalter „Automatisch starten“ die Verarbeitung direkt mit.",
                    "Optional auto-start: newly detected videos are safely queued by default, with an optional 'Auto-start' toggle to begin processing immediately.",
                ),
            ],
        }],
    },
    ChangelogRelease {
        version: "1.4.0",
        date: "2026-12-13",
        is_preview: false,
        summary: LocalizedText::new(
            "SSD-schonende „Sample-First“-Qualitätsmessung direkt im System-RAM (0 SSD-Writes für verworfene Tests & übersprungene Videos), dynamischer RAM-Quellpuffer und noch einfachere Einstellungen ohne manuelle RAM-Disk.",
            "SSD-friendly sample-first quality search directly in system RAM (0 SSD writes for discarded tests & skipped videos), dynamic RAM source buffering, and simplified settings without manual RAM disk setup.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Sample-First-Qualitätsmessung im RAM: Zieht vorab nur 3–5 kurze Ausschnitte (8–10 s) direkt in den System-RAM und führt Halbbild-Prüfung (idet) sowie die komplette VMAF-/XPSNR-Suche über Pipes rein im RAM aus. Übersprungene Videos erzeugen 0 Bytes SSD-Schreiblast.",
                        "Sample-first quality search in RAM: extracts only 3–5 short clips (8–10 s) into system RAM first and runs interlace detection (idet) plus full VMAF/XPSNR search exclusively via in-memory pipes. Skipped videos cause 0 bytes of SSD writes.",
                    ),
                    LocalizedText::new(
                        "Dynamischer RAM-Quellpuffer: Nach bestandener Analyse wird die Quelldatei bei genügend freiem System-RAM (inkl. 8 GiB Sicherheitsreserve) direkt im RAM gepuffert und per Pipe kodiert – nur die fertige, geschrumpfte Ausgabedatei landet noch lokal.",
                        "Dynamic RAM source buffer: after passing analysis, sources that fit into free system RAM (keeping an 8 GiB safety reserve) are buffered in memory and piped into the encoder so only the final shrunk output file is written locally.",
                    ),
                    LocalizedText::new(
                        "Single-Pass-Remux im SSD-Fallback: Container-Bereinigung und Sprachfilter schreiben direkt in einem Durchgang statt doppelt (`src_` + `clean_`).",
                        "Single-pass remux on SSD fallback: container cleanup and language filtering now write in a single pass instead of duplicating source and cleaned files.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Einstellungen & Dashboard vereinfacht: Die manuellen RAM-Disk-Optionen wurden entfernt, da Bitcrimp freien System-RAM jetzt vollautomatisch nutzt.",
                        "Simplified Settings & Dashboard: removed manual RAM disk options since Bitcrimp now uses free system RAM automatically.",
                    ),
                    LocalizedText::new(
                        "SQLite & ab-av1 SSD-schonend optimiert: `temp_store = MEMORY`, 64 MiB Page-Cache, `AppSettings`-RAM-Cache, weniger WAL-Status-Writes pro Job sowie `--cache false` im `ab-av1`-Fallback.",
                        "Reduced SQLite & ab-av1 disk writes: `temp_store = MEMORY`, 64 MiB page cache, in-memory `AppSettings` cache, fewer per-job WAL status writes, and `--cache false` in the `ab-av1` fallback.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.3.0",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Automatischer System-RAM-Schutz im Scheduler, schneller SSD-Arbeitsordner mit Windows-RAM-Cache als Standard und optionale RAM-Disk im Expertenbereich.",
            "Automatic system RAM guard in the scheduler, fast SSD working directory with Windows RAM caching as default, and optional RAM disk moved to advanced settings.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[LocalizedText::new(
                    "System-RAM-Schutz im Scheduler: Neben freiem GPU-VRAM berücksichtigt Bitcrimp vor dem Start weiterer paralleler Worker jetzt auch den freien System-RAM (inkl. 2 GiB Sicherheitsreserve).",
                    "System RAM guard in the scheduler: alongside free GPU VRAM, Bitcrimp now checks free system RAM (with a 2 GiB safety reserve) before launching additional parallel workers.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "SSD-Arbeitsordner als Standard: Eine feste RAM-Disk ist ab Werk deaktiviert (`ramdisk_path` leer), da Windows aktiven Speicher über den Dateisystem-Cache ohnehin automatisch im freien RAM hält.",
                        "SSD working folder as default: fixed RAM disk staging is disabled out of the box (`ramdisk_path` empty), as Windows automatically keeps active job files cached in free RAM.",
                    ),
                    LocalizedText::new(
                        "Optionale RAM-Disk in „Für Fortgeschrittene“ verschoben; die RAM-Disk-Kachel im Dashboard erscheint nur noch, wenn eine RAM-Disk aktiv konfiguriert ist.",
                        "Moved the optional RAM disk settings into Advanced Settings; the RAM disk metric on the Dashboard is now only shown when a RAM disk is actively configured.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.2.4",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Widerspruchsfreie Skip-Diagnose bei der Qualitätsanalyse und klare Farbcodierung für verschiedene Fehler- & Überspring-Gründe in Verlauf und Merkliste.",
            "Contradiction-free skip diagnosis during quality search and distinct semantic colors for failure and skip reasons in history and skip list.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[LocalizedText::new(
                    "Stichproben-Analyse (`ab-av1 crf-search`): Bei Abbruch werden jetzt alle Versuche sauber ausgewertet, sodass keine Ersparnis-Werte eines Versuchs unterhalb des Qualitätsziels mehr als „unter Minimum“ gemeldet werden. Wird das Qualitätsziel bei keinem CQ erreicht, zeigt der Verlauf den besten erreichten CQ & Qualitätswert an.",
                    "Sample analysis (`ab-av1 crf-search`): On search abort, all attempts are now evaluated properly so savings from attempts below the quality target are no longer reported as below minimum. When no CQ reaches the target, history shows the best achieved CQ and quality score.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Farbliche Unterscheidung im Verlauf & in der Merkliste: Echte Fehler leuchten Rot, Ersparnis unter Minimum Amber, größere Ausgaben Rostorange, unerreichbare Qualitätsziele Violett, Testmodus/Namenskollision Blau und Bereits-Ziel-Codec/Zu-klein Grau.",
                    "Semantic color coding in History & Skip List: real errors appear in red, below-minimum savings in amber, larger outputs in deep orange, unreachable quality targets in purple, dry-run/name collisions in blue, and already-target/too-small entries in neutral gray.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.2.3",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Behobener FFmpeg-Download (Streaming + IPv4-Fallback), echter Online-Versionsabgleich für ab-av1/ffmpeg/ffprobe und klarer Dolby-Vision-Hinweis.",
            "Fixed FFmpeg download (streaming + IPv4 fallback), real online version check for ab-av1/ffmpeg/ffprobe, and clear Dolby Vision tooltip.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[LocalizedText::new(
                    "FFmpeg-/FFprobe-Download nutzt jetzt den aktuellen GitHub-Endpoint (FFmpeg-Builds/FFmpeg-Builds), streamt Archive direkt auf die Platte und nutzt bei Abbrüchen einen automatischen Retry mit IPv4-Fallback.",
                    "FFmpeg/ffprobe download now uses the current GitHub endpoint (FFmpeg-Builds/FFmpeg-Builds), streams archives directly to disk, and retries with an automatic IPv4 fallback on connection resets.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[LocalizedText::new(
                    "Echter Online-Versionsabgleich für ab-av1, ffmpeg und ffprobe: Die Tool-Tabelle unterscheidet jetzt klar zwischen „Aktuell“, „Update verfügbar“, „Installiert (ungeprüft)“, „Installiert (Offline)“ und „Fehlt“ inklusive installierter vs. neuester Version.",
                    "Real online version comparison for ab-av1, ffmpeg, and ffprobe: the tool table now clearly distinguishes 'Up to date', 'Update available', 'Installed (unchecked)', 'Installed (Offline)', and 'Missing' with installed vs. latest versions.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Tooltip der HDR-Einstellung stellt klar, dass HDR10/HLG/BT.2020 erhalten bleibt, dynamisches Dolby Vision (RPU) beim Neukodieren jedoch nicht übernommen wird.",
                    "HDR setting tooltip now clarifies that HDR10/HLG/BT.2020 is preserved while dynamic Dolby Vision (RPU) is not carried over when re-encoding.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.2.2",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Warteschlange an Anfang/Ende verschieben, Verlauf & Statistik getrennt zurücksetzen, klarere Dashboard-Labels und robusteres History-Update.",
            "Move selected queue jobs to front/back, separate history clearing from lifetime stats reset, clearer dashboard worker labels, and normalized history updates.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Warteschlange: Einzelne oder mehrere ausgewählte Videos lassen sich per „Nach vorne“ / „Nach hinten“ direkt an den Anfang oder ans Ende der Jobreihenfolge verschieben.",
                        "Queue: Single or multiple selected videos can now be moved directly to the front or back of the processing order via 'Move to Front' / 'Move to Back'.",
                    ),
                    LocalizedText::new(
                        "Verlauf & Statistik getrennt: „Verlauf leeren“ behält den gesamten eingesparten Platz seit Installation bei; „Statistik zurücksetzen“ setzt nur die Langzeitzähler zurück.",
                        "History & stats separated: 'Clear History' preserves total space saved since installation; 'Reset Stats' resets cumulative counters without deleting history entries.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Aktive Dashboard-Worker zeigen jetzt kurze, klar benannte Angaben (z. B. „Video: 1080p“, „Stufe: CQ 37“, „Ziel: VMAF 95,5“, „Job: 42 %“) mit erklärenden Tooltips.",
                    "Active dashboard workers now show concise, self-explanatory labels (e.g. 'Video: 1080p', 'Level: CQ 37', 'Target: VMAF 95.5', 'Job: 42%') with helpful tooltips.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[LocalizedText::new(
                    "Fehlgeschlagene Verlaufseinträge werden beim erfolgreichen Neuversuch auch bei abweichender Pfad-Schreibweise automatisch aktualisiert; Alt-Fälle werden beim Start bereinigt.",
                    "Failed history entries are now reliably updated on successful retry even across path casing/separator variants, and stale entries are reconciled on startup.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.2.1",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Automatische Übernahme der vollständigen CHANGELOG-Release-Notes in GitHub Releases und latest.json.",
            "Automatic extraction of full CHANGELOG release notes into GitHub Releases and latest.json.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Changed,
            items: &[LocalizedText::new(
                "Der GitHub-Release-Workflow übernimmt ab sofort automatisch alle Änderungsdetails der jeweiligen Version aus CHANGELOG.md direkt in die GitHub-Release-Beschreibung und in latest.json.",
                "The GitHub release workflow now automatically pulls each version's full details from CHANGELOG.md into both the GitHub Release body and latest.json.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.2.0",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Kompletter Umbau auf 100 % natives Rust (Iced 0.14) ohne TypeScript/WebView2, GPU-beschleunigte Live-Graphen im Dashboard und nativer Rust-Auto-Updater.",
            "Complete rewrite to 100% native Rust (Iced 0.14) without TypeScript/WebView2, GPU-accelerated live dashboard charts, and native Rust auto-updater.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "GPU-beschleunigte Live-Graphen im Dashboard: 2-Minuten-Verlauf für FPS, GPU-Encode, CPU und VRAM mit Hover-Tooltips sowie ein interaktiver Ersparnis- & Ergebnis-Chart für abgeschlossene Encodes.",
                        "GPU-accelerated live dashboard charts: 2-minute timeline for FPS, GPU encode, CPU, and VRAM with hover tooltips, plus an interactive space-savings & outcome chart for finished encodes.",
                    ),
                    LocalizedText::new(
                        "Interaktives Vektor-Pipeline-Diagramm unter „Ablauf & Logik“ und kompakte Auslastungs-Gauges direkt unter den Hardware-Sensoren.",
                        "Interactive vector pipeline diagram in 'Workflow & Logic' and compact utilization gauges beneath each hardware sensor.",
                    ),
                    LocalizedText::new(
                        "Nativer Rust-Auto-Updater mit SHA-256-Prüfung, nativen Windows-Ordnerdialogen (rfd) und direkter Systemtheme-Erkennung.",
                        "Native Rust auto-updater with SHA-256 verification, native Windows folder dialogs (rfd), and automatic OS theme detection.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Tauri, TypeScript, React und WebView2 wurden vollständig entfernt – Bitcrimp läuft jetzt als 100 % native Rust-Binary mit deutlich geringerem RAM-Bedarf und 0 % Leerlauf-Redraws.",
                        "Tauri, TypeScript, React, and WebView2 have been completely removed — Bitcrimp now runs as a 100% native Rust binary with lower memory usage and 0% idle redraws.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.1.4",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Automatische Pause bei getrenntem Netzlaufwerk, Größenschutz nach dem Encode als „Übersprungen“, echte Prozessbaum-Abbrüche für FFmpeg-Worker und sofort sichtbare Kurzbegründungen im Verlauf.",
            "Automatic pause on disconnected storage, post-encode size guard counted as Skipped, full process-tree abort for FFmpeg workers, and at-a-glance short reasons in History.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[LocalizedText::new(
                    "Netzlaufwerk- & Laufwerks-Ausfallschutz: Ist ein Speicherort (z. B. Z:\\ oder \\\\NAS\\Share) nicht erreichbar, pausiert Bitcrimp den Scheduler automatisch mit Hinweisbanner und „Fortsetzen“-Button im Dashboard, statt Massen-Fehler zu erzeugen.",
                    "Storage disconnect guard: When a drive or network share (e.g. Z:\\ or \\\\NAS\\Share) becomes unreachable, Bitcrimp automatically pauses the scheduler with a dashboard banner and Resume button instead of failing the queue.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Klick auf „Abbrechen“ beendet laufende Jobs unter Windows jetzt inklusive des gesamten Prozessbaums (taskkill /F /T /PID), sodass keine verwaisten ffmpeg.exe-Worker mehr weiterlaufen; auch die Interlace-Prüfung (idet) ist direkt abbrechbar.",
                        "Clicking 'Abort' on Windows now terminates the entire process tree (taskkill /F /T /PID) so no orphaned ffmpeg.exe workers keep running; interlace detection (idet) is also cancellable.",
                    ),
                    LocalizedText::new(
                        "Unterschreitet ein fertig kodiertes Video das Ersparnis-Minimum oder wird größer als das Original, landet es nun sauber als „Übersprungen“ in Verlauf und Merkliste statt als roter Fehler.",
                        "If a finished encode falls below the minimum space savings or ends up larger than the original, it is now recorded as 'Skipped' in History and the Skip List instead of failing.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Der Verlauf zeigt direkt unter dem Status-Badge eine knappe Kurzbegründung für übersprungene und bekannte Fehlerfälle (z. B. „Wäre größer“, „Unter Minimum (< 12 %)“, „Bereits AV1“, „Datei/Laufwerk nicht gefunden“).",
                    "History now displays a concise one-line reason directly beneath the status badge for skipped and known failed entries (e.g. 'Would be larger', 'Below min. (< 12%)', 'Already AV1', 'File/drive not found').",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.1.3",
        date: "2026-12-12",
        is_preview: false,
        summary: LocalizedText::new(
            "Windows-Shutdown-Abbrüche sauber als Pause/Wartend behandeln, Panic-Crash-Log ergänzen und fehlgeschlagene Jobs direkt in den Verlauf verschieben.",
            "Treat Windows shutdown process terminations cleanly as interrupted/queued jobs, add a panic crash log, and move failed jobs directly to History.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Prozessabbrüche durch Windows-Neustarts oder Herunterfahren (z. B. Exit-Code 1073807364 / 0x40010004) werden jetzt als Unterbrechung erkannt – die betroffenen Jobs bleiben auf „Wartend“ statt als Fehler zu landen.",
                        "Subprocess terminations caused by Windows reboots or shutdowns (e.g. exit code 1073807364 / 0x40010004) are now recognized as interruptions and reset to 'Queued' instead of failing.",
                    ),
                    LocalizedText::new(
                        "Unerwartete Rust-Panics werden zusätzlich mit Zeitstempel in crash.log neben bitcrimp.db protokolliert.",
                        "Unexpected Rust panics are now logged with a timestamp to crash.log next to bitcrimp.db.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[LocalizedText::new(
                    "Fehlgeschlagene Jobs werden sofort aus der Warteschlange entfernt und stehen mit Fehlerdetails sowie Neustart-Button im Bereich „Verlauf & Statistik“.",
                    "Failed jobs are now removed from the Queue immediately and kept in History & Stats with error logs and retry actions.",
                )],
            },
        ],
    },
    ChangelogRelease {
        version: "1.1.2",
        date: "2026-12-11",
        is_preview: false,
        summary: LocalizedText::new(
            "Stabilerer Windows-Auto-Updater über natives Schannel-TLS, automatischen Download-Retry und direkte Fehleranzeige im Dashboard-Banner.",
            "More reliable Windows auto-updater using native Schannel TLS, automatic download retry, and inline error reporting in the dashboard update banner.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Fixed,
            items: &[LocalizedText::new(
                "Auto-Updater und HTTP-Client nutzen unter Windows natives Schannel-TLS (native-tls), versuchen fehlgeschlagene Downloads automatisch ein zweites Mal und zeigen Fehler direkt im Dashboard-Banner an.",
                "Auto-updater and HTTP client on Windows use native Schannel TLS (native-tls), automatically retry failed downloads once, and display errors directly in the dashboard banner.",
            )],
        }],
    },
    ChangelogRelease {
        version: "1.1.1",
        date: "2026-12-11",
        is_preview: false,
        summary: LocalizedText::new(
            "Laufwerksneutrale Dashboard-Begriffe, direkter Update-Hinweis im Dashboard, aktualisierte Verlaufs-Fehlereinträge bei Neustart, freundlichere Analyse-Texte und flüssigere Restzeitanzeige.",
            "Storage-agnostic dashboard labels, direct startup update banner on the dashboard, in-place history updates when retrying failed jobs, friendlier quality search messages, and smoother ETA countdowns.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[LocalizedText::new(
                    "Update-Hinweis direkt im Dashboard: Verfügbare GitHub-Updates erscheinen nach dem Start als Banner mit „Jetzt aktualisieren“, „Was ist neu?“ und Ausblenden-Button.",
                    "Dashboard update banner: Available GitHub updates appear right at the top of the dashboard after startup with 'Update Now', 'What's New', and dismiss controls.",
                )],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Changed,
                items: &[
                    LocalizedText::new(
                        "Laufwerksneutrale Begriffe im Dashboard, Ablauf & Einstellungen (z. B. „5. Speichern“ und „Speicher-I/O frei“ statt NAS-spezifischer Labels).",
                        "Storage-agnostic terminology across Dashboard, Workflow, and Settings (e.g. '5. Save' and 'Storage I/O idle' instead of NAS-only labels).",
                    ),
                    LocalizedText::new(
                        "Verlauf aktualisiert bestehende Fehlereinträge direkt, sobald ein neu angestoßener Job abgeschlossen wird oder erneut fehlschlägt.",
                        "History updates the existing failed entry in place once a retried job finishes or fails again.",
                    ),
                    LocalizedText::new(
                        "Freundlichere Statusanzeige während der Qualitätsermittlung und weich geglättete, sekundengenau herunterzählende Restdaueranzeige.",
                        "Friendlier quality search status text and smoothed, second-by-second ETA countdowns.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.1.0",
        date: "2026-12-10",
        is_preview: false,
        summary: LocalizedText::new(
            "Universelle Unterstützung für NVIDIA, Intel, AMD und CPU-Encoding (AV1, HEVC, H.264), Verlaufs-Neustart für fehlgeschlagene Videos sowie Container- & Audio-Fixes.",
            "Universal support for NVIDIA, Intel, AMD, and CPU encoding (AV1, HEVC, H.264), retry for failed history entries, plus container & audio fixes.",
        ),
        sections: &[
            ChangelogSection {
                section_type: ChangelogSectionType::Added,
                items: &[
                    LocalizedText::new(
                        "Optionaler Sprachfilter für Tonspuren & Untertitel mit automatischem Stumm-Schutz.",
                        "Optional language filter for audio tracks & subtitles with automatic mute protection.",
                    ),
                    LocalizedText::new(
                        "Universelle GPU- & Codec-Auswahl (AV1, HEVC, H.264; .mkv / .mp4; NVIDIA NVENC, Intel QSV, AMD AMF, CPU) mit Hardware-Erkennung.",
                        "Universal GPU, codec & container selection (AV1, HEVC, H.264; .mkv / .mp4; NVIDIA NVENC, Intel QSV, AMD AMF, CPU) with live hardware detection.",
                    ),
                    LocalizedText::new(
                        "Fehlgeschlagene Videos direkt im Verlauf neu starten sowie In-App-Changelog-Ansicht.",
                        "Restart failed videos directly from History plus in-app changelog viewer.",
                    ),
                ],
            },
            ChangelogSection {
                section_type: ChangelogSectionType::Fixed,
                items: &[
                    LocalizedText::new(
                        "Eingebettete Vorschaubilder (attached_pic) und Legacy-Container werden vor ab-av1 verlustfrei nach MKV bereinigt.",
                        "Embedded cover streams (attached_pic) and legacy containers are losslessly remuxed to MKV before ab-av1.",
                    ),
                    LocalizedText::new(
                        "Alle libopus-Tonumwandlungen nutzen automatisch af=aresample=async=1 gegen rückwärts springende Audio-Timestamps.",
                        "All libopus audio encodes automatically apply af=aresample=async=1 to prevent Non-monotonic DTS errors.",
                    ),
                ],
            },
        ],
    },
    ChangelogRelease {
        version: "1.0.0",
        date: "2026-12-10",
        is_preview: false,
        summary: LocalizedText::new(
            "Erstes öffentliches Windows-Release mit NSIS-Installer, signiertem GitHub-Auto-Updater, 5-Schritte-Dashboard, Smart Audio und Stichproben-Beschleunigung.",
            "First public Windows release with NSIS installer, signed GitHub auto-updater, 5-step dashboard, Smart Audio, and accelerated sample search.",
        ),
        sections: &[ChangelogSection {
            section_type: ChangelogSectionType::Added,
            items: &[
                LocalizedText::new(
                    "Intelligente Stichproben-Beschleunigung („Ausgewogen“ / „Schnell“ / „Gründlich“) verkürzt besonders 4K-Analysen deutlich.",
                    "Smart sample-search acceleration (Balanced / Fast / Thorough) significantly speeds up 4K analysis.",
                ),
                LocalizedText::new(
                    "5-Schritte-Live-Dashboard mit GPU-/VRAM-/CPU-/RAM-Telemetrie und RAM-Disk-/SSD-Staging.",
                    "5-step live dashboard with GPU/VRAM/CPU/RAM telemetry and RAM-disk/SSD staging.",
                ),
                LocalizedText::new(
                    "Smart Audio (Opus/Passthrough), automatischer HDR10-/HLG-/BT.2020-Farbraum-Erhalt, Blitz-Ordnerscan, Tool-Downloader sowie DE/EN-Oberfläche.",
                    "Smart Audio (Opus/passthrough), automatic HDR10/HLG/BT.2020 preservation, fast folder scan, tool downloader, and DE/EN UI.",
                ),
            ],
        }],
    },
];
