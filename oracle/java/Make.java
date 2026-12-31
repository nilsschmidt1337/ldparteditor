import java.awt.Font;
import java.io.File;
import java.lang.reflect.Field;
import java.math.BigDecimal;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.dialog.primgen2.PrimGen2Dialog;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.i18n.I18n;
import org.nschmidt.ldparteditor.text.*;

/** Tools that make something new: round primitives, the same with finer curves, stacks of rings and cones, and text. */
public final class Make implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        // The numbers of `type` are the constants of the dialog.
        tools.put("primitive", (v, k) -> answer(v, PrimGen2Dialog.buildPrimitiveSource(whole(k, "type", 0), whole(k, "divisions", 16), whole(k, "segments", 4),
            whole(k, "across", 16), real(k, "major", 2), real(k, "minor", 1), real(k, "width", 1), real(k, "size", 1), !"false".equals(k.get("ccw")),
            whole(k, "side", 1), "", "")));
        tools.put("substitute", (v, k) -> answer(v, substituted(whole(k, "quality", 48))));
        tools.put("ringsandcones", (v, k) -> rings(v, k));
        tools.put("txt2dat", (v, k) -> text(v, k));
    }

    private static int whole(Map<String, String> k, String key, int usual) { return Integer.parseInt(k.getOrDefault(key, "" + usual)); }
    private static double real(Map<String, String> k, String key, double usual) { return Double.parseDouble(k.getOrDefault(key, "" + usual)); }

    /** Makes a text the content of the file without reading it. */
    private static void answer(VertexManager v, String text) throws Exception {
        DatFile d = Oracle.file(v);
        d.disposeData();
        d.setText(text);
    }

    private static List<String> primitives() {
        List<String> names = new ArrayList<>();
        for (String folder : new String[] {"", "8/", "48/"})
            for (String name : new File(folder().getPath(), "p/" + folder).list())
                if (name.endsWith(".dat")) names.add(folder + name);
        names.sort(null);
        return names;
    }

    private static File folder() { return new File(org.nschmidt.ldparteditor.workbench.WorkbenchManager.getUserSettingState().getLdrawFolderPath()); }

    /** Every primitive that is replaced: its name, then the shapes that take its place. */
    private static String substituted(int quality) throws Exception {
        StringBuilder out = new StringBuilder();
        for (String name : primitives()) {
            List<String> lines = Files.readAllLines(folder().toPath().resolve("p").resolve(name), java.nio.charset.StandardCharsets.ISO_8859_1);
            List<String> finer;
            try {
                finer = PrimitiveReplacer.substitutePrimitives(name, lines, quality);
            } catch (ArithmeticException e) {
                finer = List.of("0 FAILED");
            }
            if (finer.isEmpty()) continue;
            out.append("0 FILE ").append(name).append('\n');
            for (String line : finer) if (line.matches("[2-5] .*|0 FAILED")) out.append(line).append('\n');
        }
        return out.toString();
    }

    /** The search only ends when somebody cancels it; `seconds` says after which time. */
    private static void rings(VertexManager v, Map<String, String> k) throws Exception {
        Map<String, String> own = new java.util.HashMap<>(k);
        long seconds = Long.parseLong(own.containsKey("seconds") ? own.remove("seconds") : "4");
        RingsAndConesSettings settings = Oracle.fill(new RingsAndConesSettings(), own);
        for (int i = 1; i <= 48; i++) settings.getAngles().add((String) I18n.class.getField(String.format("RCONES_ANGLE_%02d", i)).get(null));
        List<Primitive> known = new ArrayList<>();
        for (String name : primitives()) {
            Primitive p = Primitive.createPrimitive();
            p.setName(name.replace('/', '\\'));
            known.add(p);
        }
        DatFile d = Oracle.file(v);
        Throwable[] failure = {null};
        Thread search = new Thread(() -> {
            try { RingsAndCones.solve(null, d, known, settings, false); } catch (Throwable e) { failure[0] = e; }
        });
        search.start();
        search.join(seconds * 1000);
        while (search.isAlive()) {
            for (Thread t : Thread.getAllStackTraces().keySet()) cancel(t);
            search.join(100);
        }
        if (failure[0] != null) throw new Exception(failure[0]);
    }

    /** Cancels the search a thread of the original does. Its progress is only known to the thread's own code. */
    private static void cancel(Thread t) throws Exception {
        for (StackTraceElement e : t.getStackTrace()) {
            if (!e.getClassName().startsWith(RingsAndCones.class.getName())) continue;
            var unsafeField = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
            unsafeField.setAccessible(true);
            var unsafe = (sun.misc.Unsafe) unsafeField.get(null);
            Field holderField = Thread.class.getDeclaredField("holder");
            Object holder = unsafe.getObject(t, unsafe.objectFieldOffset(holderField));
            if (holder == null) return;
            Object code = unsafe.getObject(holder, unsafe.objectFieldOffset(holder.getClass().getDeclaredField("task")));
            if (code == null) return;
            for (Field f : code.getClass().getDeclaredFields()) {
                f.setAccessible(true);
                if (f.get(code) instanceof org.eclipse.core.runtime.IProgressMonitor m) m.setCanceled(true);
            }
            return;
        }
    }

    /** `font` is a file of this repository. */
    private static void text(VertexManager v, Map<String, String> k) throws Exception {
        Font font = Font.createFont(Font.TRUETYPE_FONT, Path.of("..", k.get("font")).toFile()).deriveFont((float) whole(k, "fontSize", 32));
        DatFile d = Oracle.file(v);
        int height = new BigDecimal(k.getOrDefault("height", "100")).intValue();
        var triangles = TextTriangulator.triangulateText(font, .1f, .1f, .1f, k.get("text"), real(k, "flatness", .2), real(k, "margin", 1),
            View.DUMMY_REFERENCE, d, height, whole(k, "mode", 2));
        StringBuilder out = new StringBuilder("0 !LPE Font         : " + font.getFontName() + "\n0 !LPE Font size    : " + font.getSize() + "\n0 !LPE Height (LDU) : " + height + "\n");
        for (GData triangle : triangles) out.append(triangle).append('\n');
        answer(v, out.toString());
    }
}
