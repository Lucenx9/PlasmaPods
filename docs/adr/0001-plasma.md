# PlasmaPods su Plasma 6

Le AirPods Pro 2 sono il primo dispositivo di riferimento. Il modulo Rust possiede la sessione Bluetooth. Il plasmoide Kirigami riceve lo stato e invia comandi tramite il bus di sessione. La demo usa lo stesso percorso D-Bus senza aprire Bluetooth. Un riavvio di Plasma lascia il modulo Rust in esecuzione.

La schermata principale riprende gli anelli della proposta A. Le impostazioni integrano le barre della C. Il simbolo Coppia misura 22 pixel logici se il pannello lo consente. Il ramo locale `prototype/plasma` conserva la decisione e i riferimenti visivi.

Nessun riavvio di WirePlumber, nessuna forzatura del codec, nessuna attivazione automatica della radio. BlueZ gestisce associazione e connessione audio. La perdita del canale di controllo non deve interrompere l'audio.
