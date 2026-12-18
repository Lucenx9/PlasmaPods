# PlasmaPods 214 · Controllo del canale AACP su Fedora 45

La sonda verifica se Linux riceve frame sul canale AACP prima del controllo della MTU e quanti ne accetta il socket. È una prova diagnostica facoltativa per la [PR 216, commit 5a08b41](https://github.com/Lucenx9/PlasmaPods/commit/5a08b4150a9791a1026b610e774990165685d03e). Puoi usare la build già installata.

## Un tentativo

1. Sul PC Fedora 45 x86_64, verifica che il servizio utente sia attivo e che `bpftrace` sia disponibile. Per installarlo, se manca, il comando è `sudo dnf install bpftrace`. La sonda richiede privilegi di amministratore per collegarsi alle funzioni del kernel. Puoi leggerne il sorgente in [`aacp-214.bt`](aacp-214.bt) prima di eseguirla.
2. Indossa le AirPods, tieni la musica già in riproduzione, chiudi eventuali test microfono e lascia invariate le opzioni di PlasmaPods e WirePlumber. La sorgente HD deve essere pronta, senza una cattura già in corso.
3. Nella cartella che contiene `aacp-214.bt`, esegui questo blocco in Bash da utente normale.

```bash
pid=$(systemctl --user show --property=MainPID --value plasmapods.service)
if [[ "$pid" =~ ^[1-9][0-9]*$ ]] && [[ $(cat "/proc/$pid/comm") == plasmapods ]]; then
    inizio=$(date +%s)
    sudo /usr/bin/bpftrace -q ./aacp-214.bt "$pid"
    journalctl --user -u plasmapods.service --since "@$inizio" --no-pager -o cat |
        grep -E '^HD microphone (A2DP|startup):'
else
    echo 'Servizio PlasmaPods non attivo. Prova interrotta.'
fi
```

4. Quando compare **PRONTO**, apri una sola volta **PlasmaPods HD** in Discord e attendi il timeout. Se funziona, termina tu la prova. La sonda si chiude dopo la coppia di invii attesa o dopo 90 secondi. Puoi interromperla con Ctrl+C. La chiusura della sonda lascia invariata la cattura di Discord.
5. Condividi solo la riga `AACP-214` e le due righe `HD microphone A2DP` e `HD microphone startup` dello stesso tentativo. Se mancano le sonde del kernel, se il sistema le blocca o se compare `INCONCLUDENTE`, il test non dà un risultato. Mantieni attive le protezioni di sistema. Non inviare registrazioni, dump o identificativi.

## Lettura dei contatori

- `ms` misura la durata fra i due invii. La sonda riconosce i candidati START e STOP dalla [lunghezza di 19 e 12 byte](https://github.com/Lucenx9/PlasmaPods/blob/5a08b4150a9791a1026b610e774990165685d03e/src/microphone.rs#L22-L25) e verifica il risultato delle chiamate. Il confronto richiede un solo tentativo senza altri comandi, una durata coerente col log e lo stesso valore di `mtu`. L’invio locale riuscito non conferma la ricezione da parte degli auricolari.
- `l2cap` conta i frame in ingresso già ricomposti per la stessa connessione e lo stesso canale locale, prima del [controllo MTU in Linux 7.3.9](https://github.com/gregkh/linux/blob/v7.3.9/net/bluetooth/l2cap_core.c#L7140-L7188). Zero significa che nessun frame ha raggiunto quel punto nella finestra osservata. Restano possibili perdite a monte, nel controller o durante la ricomposizione.
- `ge28` conta i frame di almeno 28 byte. È il [minimo per un pacchetto con un’unità audio](https://github.com/Lucenx9/PlasmaPods/blob/5a08b4150a9791a1026b610e774990165685d03e/src/microphone/framing.rs#L4-L22). Anche messaggi di altro tipo possono avere questa lunghezza. La sonda non legge gli opcode, gli indirizzi Bluetooth o il contenuto dei frame.
- `oltre_mtu` conta i frame che superano la MTU di ricezione all’avvio. `socket_ok` e `socket_err` contano rispettivamente i successi e gli errori della [funzione di ricezione del socket in modalità Basic](https://github.com/gregkh/linux/blob/v7.3.9/net/bluetooth/l2cap_sock.c#L1651-L1712).
- Se `l2cap > 0` e `socket_ok = 0`, controllare il tratto fra L2CAP e il socket. Se `socket_ok > 0` e PlasmaPods riporta `AACP rx=0`, controllare la lettura del socket e la tempistica. Le finestre sono leggermente diverse perché PlasmaPods smette di contare prima del proprio STOP. Un frame isolato al limite della finestra non basta a dimostrare una perdita.

## Verifica in laboratorio

Provata su Fedora 45 x86_64 in QEMU con kernel 7.3.9-300.fc45, [pacchetto bpftrace 0.26.1-2.fc45](https://packages.fedoraproject.org/pkgs/bpftrace/bpftrace/), [sonde fentry e fexit](https://bpftrace.org/docs/release_026/language) e due adattatori Bluetooth virtuali. Cinque prove con dati sintetici hanno distinto il silenzio, un rapporto di 13 byte, tre frame lasciati in coda, una sequenza di 55 frame e un socket saturo. In ogni prova quattro frame su un altro canale e uno precedente a START sono stati esclusi. La disponibilità delle sonde dipende dalla build del kernel e dalle protezioni attive sul PC. Nessun test automatico ha usato cuffie reali.
