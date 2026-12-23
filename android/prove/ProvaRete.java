package it.posta.app;
import java.io.*; import java.util.*;
public class ProvaRete {
  static int n; static void ok(boolean b, String s) { n++; if (!b) { System.out.println("NO: " + s); System.exit(1); } }
  public static void main(String[] a) throws Exception {
    String[][] v = {{"posta.example.com","https://posta.example.com"},{" https://10.0.0.1:8443/x?y#z ","https://10.0.0.1:8443"},{"HTTPS://Posta.Example.com:443/","https://posta.example.com"},{"",null},{"http://x.it",null},{"file:///etc/passwd",null},{"javascript:alert(1)",null},{"https://a:b@x.it",null},{"https://",null},{"https://x.it:99999",null}};
    for (String[] x : v) ok(Objects.equals(Rete.indirizzo(x[0]), x[1]), x[0] + " -> " + Rete.indirizzo(x[0]));
    String b = "https://10.0.0.1:8443";
    ok(Rete.nostro(b + "/api", b), "nostro"); for (String s : new String[]{"https://10.0.0.1/","https://10.0.0.1:8443@evil.it/","https://10.0.0.1:8443.evil.it/","http://10.0.0.1:8443/","about:blank","blob:"+b+"/x",null}) ok(!Rete.nostro(s, b), "non nostro " + s);
    for (String s : new String[]{"//evil.it","/\\evil.it","https://x",null,"javascript:1"}) ok(Rete.percorso(s) == null, "percorso " + s); ok("/x?y".equals(Rete.percorso("/x?y")), "percorso buono");
    List<String> e = new ArrayList<>(); Rete.eventi(new ByteArrayInputStream(": vivo\n\nevent: pronto\ndata: 12\n\nid: 3\nevent:avviso\ndata: {\"id\":1,\ndata: \"x\":2}\n\nevent: tronco\n".getBytes()), new Rete.Ascolto() { public void vivo() {} public void evento(String n, String d) { e.add(n + "=" + d); } });
    ok(e.toString().equals("[pronto=12, avviso={\"id\":1,\"x\":2}]"), e.toString());
    if (a.length > 0) {
      Rete.Esito r = Rete.prova(a[0], null); ok(!r.ok && r.errore == null && a[1].equals(r.impronta), "impronta " + r.impronta + " / " + r.errore);
      ok(Rete.prova(a[0], r.chiave).ok, "con chiave"); Rete.Esito c = Rete.prova(a[0], "AAAA"); ok(!c.ok && c.errore.contains("cambiato"), "chiave diversa " + c.errore);
      ok(Rete.prova("https://127.0.0.1:1", null).errore.contains("non risponde"), "spento");
    }
    System.out.println("Rete: " + n + " controlli passati");
  }
}
