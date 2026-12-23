package it.posta.app;
import java.nio.charset.StandardCharsets; import java.security.*; import java.util.Base64;
public class ProvaPacchetto {
  static int n; static void ok(boolean b, String s) { n++; if (!b) { System.out.println("NO: " + s); System.exit(1); } }
  public static void main(String[] a) throws Exception {
    KeyPairGenerator g = KeyPairGenerator.getInstance("EC"); g.initialize(256); KeyPair k = g.generateKeyPair(), altra = g.generateKeyPair();
    byte[] t = "{\"versione\":\"0.10.0\"}".getBytes(StandardCharsets.UTF_8); Signature s = Signature.getInstance("SHA256withECDSA"); s.initSign(k.getPrivate()); s.update(t);
    byte[] b = (Base64.getEncoder().encodeToString(s.sign()) + "\n" + new String(t, StandardCharsets.UTF_8)).getBytes(StandardCharsets.UTF_8);
    String p = Base64.getEncoder().encodeToString(k.getPublic().getEncoded());
    ok("{\"versione\":\"0.10.0\"}".equals(Pacchetto.verificato(b, p)), "firma buona");
    ok(Pacchetto.verificato(b, Base64.getEncoder().encodeToString(altra.getPublic().getEncoded())) == null, "altra chiave");
    b[b.length - 3] ^= 1; ok(Pacchetto.verificato(b, p) == null, "testo cambiato"); ok(Pacchetto.verificato(new byte[] { 1 }, p) == null && Pacchetto.verificato("??\nx".getBytes(), p) == null, "rotto");
    Pacchetto x = new Pacchetto(); x.versione = "0.10.0"; x.file = "Posta-0.10.0.apk"; x.sha256 = "ab".repeat(32); x.misura = 5;
    ok(x.buono("0.9.9") && !x.buono("0.10.0") && !x.buono("1.0.0") && !x.buono("boh"), "confronto"); x.file = "../x"; ok(!x.buono("0.1.0"), "percorso");
    for (String v : new String[] { "1.2", "1.2.3.4", "1.-2.3", "a.b.c", "", null }) ok(Pacchetto.numero(v) == -1, "versione " + v);
    System.out.println("Pacchetto: " + n + " controlli passati");
  }
}
