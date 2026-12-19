# HANGAR 07   /   Schleusentest

Koop-Greybox für zwei Spieler. Bevy 0.20.1, Rust 1.100.1. Linux x86-64, glibc ab 2.35, Vulkan,
X11 oder XWayland. Zum Spielen brauchst du weder Rust noch einen Editor.
Entpacke das Archiv in einen beschreibbaren Ordner und öffne dort ein Terminal.

## Start

- Allein erkunden oder Spiel hosten mit `./hangar07`
- Auf einem zweiten PC im selben vertrauenswürdigen LAN mit `./hangar07 192.168.1.20` beitreten.
  Ersetze die Beispieladresse durch die LAN-IPv4 des Hosts (siehe `hostname -I`).
  Der Host braucht eingehendes UDP auf Port 37007 im LAN. Keine Portweiterleitung.
- Zwei Fenster am selben PC mit `./duo.sh`. Das zweite Fenster öffnet sich über dem ersten.
  Mit Esc und Alt+Tab wechseln. Gast schließen beendet bei diesem Skript beide Prozesse.
  Für unabhängige Fenster Host und Gast getrennt starten, als Gast `./hangar07 127.0.0.1`.

## Ziel

Geht links und rechts über die Rampen zu A und B. Auf jeder Platte muss gleichzeitig
eine Person stehen. Bleibt beim Fensterwechsel einfach auf der Platte stehen.
Sobald das Tor offen ist, geht zusammen durch die Mitte auf das grüne Feld dahinter.
R startet auf dem Host eine neue Runde. Allein bleibt das Tor geschlossen.

Klick bindet die Maus, Esc gibt sie frei. WASD bewegt dich, linke Umschalttaste sprintet,
Leertaste springt, Maus oder Pfeiltasten drehen die Kamera. F1 schaltet das HUD um.
Beenden über das Fenster oder Alt+F4.

## Live anpassen

Bearbeite im laufenden Spiel die Datei `hangar.cfg` neben der ausführbaren Datei des Hosts.
Ändere zum Beispiel in der ersten Datenzeile 4.6 in 6.0 und speichere. Beide Fenster
sollten 6.0 m/s und einen höheren LIVE-Zähler anzeigen. Der Host prüft alle 250 ms,
F5 prüft sofort. Bei CFG FEHLER bleibt die letzte gültige Einstellung aktiv.
Die Zähler laufen pro Prozess, auch beim erneuten Beitritt gilt die Host-Konfiguration.

Die sechs Kistenzeilen geben X, Z, Breite, Tiefe und Höhe in Metern an.
X wächst nach rechts, Z zum Start. Breite, Tiefe und Höhe je 0.25 bis 4.
Die Kanten müssen innerhalb von X ±4.8 und Z ±9 bleiben. Die Kollisionsflächen
ändern sich mit. Ein neuer Host erzeugt eine fehlende Datei mit den Standardwerten.
Rust-Code, Rampen und Tor brauchen einen neuen Build.

## Grenzen

LAN-Prototyp mit direktem UDP, maximal einem Gast, vertrauensbasierten Spielerpositionen
und vom Host gesteuertem Tor. Keine Anmeldung, kein Matchmaking, kein Schutz gegen
Manipulation. Die Spieler können durcheinandergehen. Die FPS im HUD sind die tatsächlichen
Bildwechsel inklusive möglicher VSync-Begrenzung. Zwei Fenster teilen sich die GPU.

## GitHub-Updates

Mit U prüfst du das neueste GitHub-Release. Für Hinweise zur Einrichtung siehe START.txt im Startpaket. Auf dem Host aktualisiert eine neue Konfiguration die Spielwelt für beide. Der Spielcode aktualisiert sich auf jedem Gerät separat.

Im Projektordner bauen: `cargo test --release --locked` und `cargo build --release --locked`.
Mit `bash release.sh` entstehen die drei Release-Dateien release.txt, hangar07.gz und hangar.cfg. Das Versionsmerkmal für einen Neustart ist der Hash der Rust-Quellen, des Updaters und der Build-Dateien. Der Workflow veröffentlicht nur den Standardbranch main oder master.
