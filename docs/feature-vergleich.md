# Riplet im Vergleich mit anderen Diktier-Apps

Stand 20.12.2026 · Desktop-Diktat unter Windows · 16 Vorschläge

Die Tabellen dokumentieren den Ausgangsstand vor der Umsetzung. Die neuen Funktionen, Beta-Hinweise und Tastenkürzel sind im [Benutzerhandbuch](usage.md) beschrieben.

Die Reihenfolge ist eine Produktempfehlung. Vorrang haben Funktionen, die bei kurzen Diktaten wiederholt Zeit sparen, Fehler abfangen oder die Kontrolle über lokale Daten verbessern. Die Beispiele skizzieren eine mögliche Umsetzung in Riplet. Die verlinkten Projekte belegen die jeweilige Grundfunktion. Grundlage sind Quellcode und Projektdokumentation, ohne Praxistest oder Geschwindigkeitsmessung.

## 1. Das tägliche Diktieren erleichtern

| Nr. | Funktion und Vorbild | Was in Riplet fehlt | Erste sinnvolle Umsetzung |
|---|---|---|---|
| 1 | **Letztes Diktat erneut einfügen** · [Hex](https://github.com/anomalyco/hex#what-it-does), [Amical](https://github.com/amicalhq/amical#readme) | Nach einem Fokusfehler muss man den Text manuell kopieren. | Cursor an die richtige Stelle setzen und per eigenem Kürzel den letzten fertigen Text einfügen. Abgebrochene Diktate ausschließen. |
| 2 | **Zum Sprechen gedrückt halten** · [Handy](https://github.com/cjpais/Handy#how-it-works) | Riplet schaltet die Aufnahme mit einem Kürzel ein und aus. | Kurzes Tippen schaltet wie bisher um. Halten startet die Aufnahme, Loslassen beendet sie. Escape verwirft in beiden Fällen. |
| 3 | **Ohne Textmodell diktieren** · [FluidVoice](https://github.com/altic-dev/FluidVoice#readme), [SayIt](https://github.com/crosswk/SayIt#choose-how-it-runs) | Die Modellprüfung verlangt beide Modelle und jedes erfolgreiche Diktat durchläuft die Bereinigung. | Für den ersten Start reicht das Sprachmodell. Wer Rohtext wählt, erhält ihn direkt. Eine spätere Bereinigung im Verlauf bleibt möglich. Satzzeichen separat prüfen, da das Streaming sie derzeit abschaltet. |
| 4 | **Einfügemethode wählen** · [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L531-L556) | Windows simuliert Tastatureingaben. Kopieren ist eine separate Aktion. | Alternativ über die Zwischenablage einfügen und deren vorherigen Inhalt wiederherstellen. Bei unklarem Fensterfokus oder möglicher Teileingabe keinen automatischen zweiten Versuch starten. |
| 5 | **Aufbewahrung getrennt regeln** · [Hex](https://github.com/anomalyco/hex#what-it-does), [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L791-L800), [FluidVoice](https://github.com/altic-dev/FluidVoice#readme) | Einzelne Einträge lassen sich löschen. Eine automatische Löschfrist und ein Schalter für Audio fehlen. | Beispielsweise Text sieben Tage behalten und nach erfolgreichem Diktat kein Audio speichern. Für fehlgeschlagene Aufnahmen die Wiederherstellung und deren Frist separat erklären. |
| 6 | **Mit Windows im Hintergrund starten** · [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L502-L510) | Autostart und ein Menü im Infobereich fehlen. | Optional bei der Anmeldung starten, ohne das Hauptfenster zu öffnen. Im Menü den Status anzeigen und Öffnen sowie Beenden anbieten. |

## 2. Bessere Texte mit weniger Nacharbeit

| Nr. | Funktion und Vorbild | Was in Riplet fehlt | Erste sinnvolle Umsetzung |
|---|---|---|---|
| 7 | **Schreibstil je App** · [Hex](https://github.com/anomalyco/hex#what-it-does), [Voquill](https://github.com/voquill/voquill#screenshots), [OpenTypeless](https://github.com/tover0314-w/opentypeless#readme) | Ein fester Formatierungsauftrag gilt für alle Zielprogramme. | Outlook erhält Absätze, Teams kurze Sätze, der Code-Editor möglichst wörtlichen Text. Als Auslöser genügt zunächst der Prozessname. |
| 8 | **Markierten Text per Stimme bearbeiten** · [OpenWhispr](https://github.com/OpenWhispr/openwhispr#features), [SayIt](https://github.com/crosswk/SayIt#why-sayit) | Riplet verarbeitet die Aufnahme als neuen Text. Eine Anweisung für bestehenden Text fehlt. | Absatz markieren, eigenes Kürzel drücken und „Kürze auf zwei Sätze“ sagen. Änderung vor dem Ersetzen anzeigen. Nur die explizite Auswahl lesen. |
| 9 | **Aus Korrekturen lernen** · [OpenWhispr](https://github.com/OpenWhispr/openwhispr/blob/34ff0ff1f924b51e448237483fc3c46e6e3b1b23/src/helpers/ipcHandlers.js#L2251-L2300) | Wörterbucheinträge werden manuell angelegt. | Nach „Ripplett“ → „Riplet“ die Schreibweise zum Speichern vorschlagen. Zunächst auf Korrekturen im Scratchpad beschränken, damit keine anderen Programme beobachtet werden müssen. |
| 10 | **Mehrzeilige Textbausteine** · [Amical](https://github.com/amicalhq/amical#readme), [Muesli](https://github.com/Muesli-HQ/muesli#features) | Das vorhandene Wörterbuch gibt dem Modell Schreibweisen vor. Beide Felder sind auf 200 Zeichen begrenzt. | „Meine Signatur“ fügt eine mehrzeilige Vorlage exakt ein. Links und Zeilenumbrüche bleiben auch ohne Textmodell erhalten. |
| 11 | **Direkt übersetzen** · [OpenWhispr](https://github.com/OpenWhispr/openwhispr#features), [SayIt](https://github.com/crosswk/SayIt#why-sayit) | Die Spracherkennung erkennt die Eingabesprache. Der Textauftrag bewahrt sie. | Mit einem zweiten Kürzel Deutsch sprechen und Englisch einfügen. Das normale Diktat bleibt in der gesprochenen Sprache. |
| 12 | **Erfolgreiche Aufnahmen neu erkennen** · [Voicetypr](https://github.com/ideaplexa/voicetypr#features), [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L704-L712) | „Clean up again“ formatiert den alten Rohtext. Die erneute Spracherkennung ist für Fehlerfälle vorgesehen. | Nach einer falsch erkannten Sprache das gespeicherte Audio erneut auswerten. Vor dem Übernehmen beide Fassungen zeigen. Die Qualität der kompakten Audiodatei prüfen. |

## 3. Je nach Nutzungsprofil ergänzen

| Nr. | Funktion und Vorbild | Was in Riplet fehlt | Erste sinnvolle Umsetzung |
|---|---|---|---|
| 13 | **Lange Diktate pausieren** · [hyprwhspr](https://github.com/goodroot/hyprwhspr#readme), [FluidVoice](https://github.com/altic-dev/FluidVoice#readme) | Nach fünf Minuten ist Schluss. Eine Pause innerhalb derselben Aufnahme fehlt. | Im Scratchpad pausieren, fortsetzen und längere Texte abschnittsweise sichern. |
| 14 | **Audiodateien importieren** · [OpenWhispr](https://github.com/OpenWhispr/openwhispr#features), [FluidVoice](https://github.com/altic-dev/FluidVoice#readme) | Die Wiederherstellung akzeptiert nur eigene fehlgeschlagene Aufnahmen. | Eine vorhandene Sprachnotiz ins Fenster ziehen und das Ergebnis zunächst als Vorschau öffnen. |
| 15 | **Andere Audioquellen absenken** · [hyprwhspr](https://github.com/goodroot/hyprwhspr#readme), [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L813-L816) | Riplet zeigt den Mikrofonpegel an, regelt aber keine laufende Wiedergabe. | Musik während der Aufnahme leiser stellen und die Lautstärke auch nach Abbruch oder Fehler wiederherstellen. |
| 16 | **Sprachmodell kurz geladen halten** · [Handy](https://github.com/cjpais/Handy/blob/da0efb5e43273ce8bd5901362079726b9843d62d/src/i18n/locales/en/translation.json#L573-L585) | Riplet entlädt die Spracherkennung vor der Textbereinigung, um Arbeitsspeicher zu sparen. | Zuerst für Diktate ohne Textmodell erproben. Bei mehreren kurzen Diktaten Zeit bis zum ersten Wort und RAM-Verbrauch messen. |

## Was bereits vorhanden ist

Riplet hat ein Live-Overlay, automatische Sprachwahl, Mikrofontest, lokale Modellverwaltung, ein Wörterbuch mit Erkennungshilfen, gesprochene Satzzeichen, Listenformatierung, ein automatisch gespeichertes Scratchpad sowie einen durchsuchbaren Verlauf mit Audiowiedergabe, Rohtext und erneuter Bereinigung. Diese Funktionen sind daher keine eigenen Vorschläge.

**Prüfstellen in Riplet** · [Oberfläche und Befehle](../src/ipc.ts) · [Aufnahmeeinstellungen](../src/pages/Settings.tsx) · [Verlauf](../src/Entries.tsx) · [Modellprüfung und Verarbeitung](../src-tauri/src/lib.rs) · [Windows-Eingabe](../src-tauri/src/platform/windows/mod.rs) · [Spracherkennung](../src-tauri/src/streaming.rs) · [Textauftrag](../src-tauri/src/prompt.rs) · [Speicherung](../src-tauri/src/storage.rs) · [Aufnahmelimit](../src-tauri/src/audio.rs)
