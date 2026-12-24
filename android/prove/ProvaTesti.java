package it.posta.app;
import java.nio.file.*; import java.util.*; import java.util.regex.*;
/** Ogni testo dell'app è tradotto, niente avanza e i segnaposto tornano. Argomento: la cartella con il codice. */
public class ProvaTesti {
  static int n; static void ok(boolean b, String s) { n++; if (!b) { System.out.println("NO: " + s); System.exit(1); } }
  static List<String> posti(String s) { List<String> l = new ArrayList<>(); for (Matcher m = Pattern.compile("\\{\\d\\}").matcher(s); m.find(); ) l.add(m.group()); Collections.sort(l); return l; }
  public static void main(String[] a) throws Exception {
    Map<String, String[]> tutti = new HashMap<>();
    for (String[] t : Testi.TUTTI) { ok(t.length == 3 && tutti.put(t[0], t) == null, "riga doppia o incompleta: " + t[0]); for (String x : t) ok(!x.isBlank() && posti(x).equals(posti(t[0])), t[0] + " -> " + x); }
    Set<String> usati = new HashSet<>();
    Pattern p = Pattern.compile("(?:\\btr\\(|\\bdi\\((?:(?:c|a|this), )?|errore = |detto = )\"((?:[^\"\\\\]|\\\\.)*)\"");
    try (DirectoryStream<Path> d = Files.newDirectoryStream(Path.of(a[0]), "*.java")) {
      for (Path f : d) if (!f.endsWith("Testi.java")) for (Matcher m = p.matcher(Files.readString(f)); m.find(); ) { usati.add(m.group(1)); ok(tutti.containsKey(m.group(1)), "da tradurre in " + f.getFileName() + ": " + m.group(1)); }
    }
    for (String k : tutti.keySet()) ok(usati.contains(k), "non serve più: " + k);
    ok(Testi.nella("de", "Scarico {0}", "{0}$1.pdf").equals("Lade {0}$1.pdf herunter"), "i valori non si rileggono");
    ok(Testi.nella("it", "Scarico {0}", "x").equals("Scarico x") && Testi.nella("fr", "Chiudi").equals("Chiudi"), "italiano");
    ok("de".equals(Testi.scelta("__Host-posta=x; posta_lingua=de")) && Testi.scelta("posta_lingua=xx") == null && Testi.scelta("xposta_lingua=de") == null && Testi.scelta(null) == null, "biscotto");
    System.out.println("Testi: " + n + " controlli passati, " + usati.size() + " testi");
  }
}
