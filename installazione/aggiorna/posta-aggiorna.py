#!/usr/bin/python3 -I
"""Aggiorna Posta nel suo contenitore. Gira sull'host Proxmox: così il contenitore non deve vedere la rete interna.
Prende da GitLab solo pacchetti firmati con la nostra chiave e solo versioni più nuove; se la nuova non parte torna la vecchia."""
import base64, hashlib, json, os, re, subprocess, sys, tempfile

D = "/root/posta-aggiorna"
MASSIMO = 200 * 1024 * 1024


def dati():
    d = dict(r.split("=", 1) for r in open(f"{D}/gettone").read().split())
    if not re.fullmatch(r"https://[\w.:-]+", d["GITLAB"]):
        raise SystemExit("GITLAB deve essere https://…")
    return d["GITLAB"], str(int(d["CT"])), int(d["PACCHETTI_ID"]), d["LEGGI"]


def prendi(url, gettone, dove, massimo):
    # Il gettone passa da stdin: sulla riga di comando lo vedrebbe chiunque elenchi i processi.
    subprocess.run(["curl", "-qsSf", "--proto", "=https", "--cacert", f"{D}/gitlab.crt", "--connect-timeout", "10", "--max-time", "600", "--max-filesize", str(massimo), "-H", "@-", "-o", dove, url],
                   input=f"Deploy-Token: {gettone}\n", text=True, check=True)
    if os.path.getsize(dove) > massimo:
        raise SystemExit("file troppo grande")


def numero(v):
    if not re.fullmatch(r"\d{1,4}\.\d{1,4}\.\d{1,4}", v):
        raise SystemExit("versione illeggibile")
    return tuple(map(int, v.split(".")))


def leggi(f):
    try:
        return open(f"{D}/{f}").read().strip()
    except FileNotFoundError:
        return "0.0.0"


def scrivi(f, t):
    with open(f"{D}/{f}.nuovo", "w") as o:
        o.write(t + "\n")
    os.replace(f"{D}/{f}.nuovo", f"{D}/{f}")


def main():
    os.umask(0o077)
    gitlab, ct, progetto, gettone = dati()
    base = f"{gitlab}/api/v4/projects/{progetto}/packages/generic"
    with tempfile.TemporaryDirectory(dir=D) as t:
        prendi(f"{base}/avviso/1.0.0/ultima.txt", gettone, f"{t}/ultima", 65536)
        firma, _, avviso = open(f"{t}/ultima", "rb").read().partition(b"\n")
        open(f"{t}/firma", "wb").write(base64.b64decode(firma, validate=True))
        open(f"{t}/avviso", "wb").write(avviso)
        # Prima la firma, poi si legge il contenuto.
        subprocess.run(["openssl", "dgst", "-sha256", "-verify", f"{D}/chiave.pub", "-signature", f"{t}/firma", f"{t}/avviso"], check=True, stdout=subprocess.DEVNULL)
        a = json.loads(avviso)
        v, s = a["versione"], a["server"]
        if numero(v) <= numero(leggi("installata")):
            return
        if v == leggi("fallita") and "--riprova" not in sys.argv:
            return print(f"la {v} non era partita: salto (posta-aggiorna --riprova per ritentare)")
        prendi(f"{base}/posta/{v}/posta-server.tgz", gettone, f"{t}/pacchetto", MASSIMO)
        if hashlib.sha256(open(f"{t}/pacchetto", "rb").read()).hexdigest() != s["sha256"]:
            raise SystemExit("il pacchetto non corrisponde a quello firmato")
        subprocess.run(["pct", "push", ct, f"{t}/pacchetto", "/root/posta-nuova.tgz", "--perms", "600"], check=True)
        subprocess.run(["pct", "push", ct, f"{D}/dentro.sh", "/root/posta-dentro.sh", "--perms", "700"], check=True)
    if subprocess.run(["pct", "exec", ct, "--", "bash", "/root/posta-dentro.sh", v]).returncode:
        scrivi("fallita", v)
        raise SystemExit(f"la {v} non è partita: è tornata la versione di prima")
    scrivi("installata", v)
    print(f"Posta aggiornata alla {v}")


main()
