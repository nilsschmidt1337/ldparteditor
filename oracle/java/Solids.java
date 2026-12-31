import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.Shell;
import org.nschmidt.csg.CSG;
import org.nschmidt.csg.CSGOptimizerEdgeCollapse;
import org.nschmidt.csg.CSGOptimizerTJunction;
import org.nschmidt.csg.CSGOptimizerUnificator;
import org.nschmidt.csg.CSGType;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.PathTruderSettings;
import org.nschmidt.ldparteditor.helper.composite3d.SelectorSettings;
import org.nschmidt.ldparteditor.helper.compositetext.Inliner;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;

/**
 * Solid bodies and the path tool.
 * <ul>
 * <li>{@code solids}: replaces every {@code CSG_COMPILE} by its triangles, as inlining does. With {@code text=} the
 * part has these lines instead of its own, with {@code |} between them. With {@code reduced=true} the optimiser first
 * runs until it finds nothing more.
 * <li>{@code solid-translate} and so on: the tool with this name, on selected bodies too. {@code copies=true} also
 * selects {@code CSG_TRANSFORM} lines, as a click does.
 * <li>{@code sweep}: PathTruder; {@code sweep-lines} does it with all lines of {@code text=}.
 * </ul>
 */
public final class Solids implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        tools.put("solids", Solids::inline);
        tools.put("sweep", (v, k) -> v.pathTruder(Oracle.fill(new PathTruderSettings(), k), true, null));
        tools.put("sweep-lines", (v, k) -> {
            replace(Oracle.file(v), k.remove("text"));
            v.selectAll(new SelectorSettings(), true);
            tools.get("sweep").run(v, k);
        });
        for (String name : new String[] {"translate", "rotate", "scale", "swap", "round", "colour"}) {
            Oracle.Tool tool = tools.get(name);
            tools.put("solid-" + name, (v, k) -> { selectBodies(Oracle.file(v), k); tool.run(v, k); });
        }
    }

    /** What the window's thread shows progress on. */
    static class Shown extends Oracle.Quiet {
        static Shell shell;
        @Override public Shell getShell() { return shell; }
    }

    private static List<GDataCSG> lines(DatFile d) {
        List<GDataCSG> found = new ArrayList<>();
        for (GData g = d.getDrawChainStart(); (g = g.getNext()) != null;) if (g instanceof GDataCSG c) found.add(c);
        return found;
    }

    /** Bodies of an earlier job on a file with the same name are still known and would be selected. */
    private static void selectBodies(DatFile d, Map<String, String> k) {
        List<GDataCSG> own = lines(d);
        GDataCSG.getSelection(d).retainAll(own);
        if ("true".equals(k.get("copies"))) for (GDataCSG c : own) if (c.getCSGtype() == CSGType.TRANSFORM) GDataCSG.getSelection(d).add(c);
    }

    private static Object call(Class<?> of, String name, Object on, Class<?>[] types, Object... values) throws Exception {
        Method m = of.getDeclaredMethod(name, types);
        m.setAccessible(true);
        return m.invoke(on, values);
    }

    private static Object field(Class<?> of, String name, Object on) throws Exception {
        Field f = of.getDeclaredField(name);
        f.setAccessible(true);
        return f.get(on);
    }

    /** Gives a part other lines. */
    private static void replace(DatFile d, String lines) {
        d.setText(lines.replace("|", "\r\n"));
        Project.getUnsavedFiles().add(d);
        d.parseForData(false);
    }

    private static void inline(VertexManager v, Map<String, String> k) throws Exception {
        DatFile d = Oracle.file(v);
        // These would stay from the part before.
        CSGOptimizerTJunction.epsilon = .1;
        CSGOptimizerEdgeCollapse.epsilon = .9999;
        CSGOptimizerUnificator.epsilon = .1;
        if (k.containsKey("text")) replace(d, k.get("text"));
        // The first pass only finds the lines that belong to a mesh, which resets everything on the way.
        for (int pass = 0; pass < 2; pass++) {
            call(GDataCSG.class, "fullReset", null, new Class<?>[] {DatFile.class}, d);
            GDataCSG.forceRecompile(d);
            d.setOptimizingCSG(true);
            for (GDataCSG c : lines(d)) call(GDataCSG.class, "drawAndParse", c, new Class<?>[] {org.nschmidt.ldparteditor.composite.Composite3D.class, DatFile.class, boolean.class}, null, d, false);
        }
        if ("true".equals(k.get("reduced"))) for (GDataCSG c : lines(d)) {
            CSG body = (CSG) field(GDataCSG.class, "compiledCSG", c);
            if (c.getCSGtype() != CSGType.COMPILE || body == null) continue;
            for (int i = 0; i < 100_000 && (double) field(CSG.class, "failureStrike", body) < 100; i++) {
                body.getResult(d);
                CSG.EXECUTOR_SERVICE.submit(() -> { }).get();
                if (!d.isOptimizingCSG()) break;
            }
        }
        show();
        Inliner.datfile = d;
        for (GDataCSG c : lines(d)) {
            if (c.getCSGtype() != CSGType.COMPILE) continue;
            String[] text = {null};
            Display.getDefault().syncExec(() -> text[0] = c.inlinedString(BFC.NOCERTIFY, LDConfig.getColour16()));
            GData0 comment = new GData0(String.join("\r\n", text[0].split("<br>")), View.DUMMY_REFERENCE);
            GData before = c.getBefore(), next = c.getNext();
            Integer number = d.getDrawPerLineNoClone().getKey(c);
            before.setNext(comment);
            comment.setNext(next);
            d.getDrawPerLineNoClone().put(number, comment);
            if (next == null) d.setDrawChainTail(comment);
        }
        Inliner.datfile = null;
    }

    private static void show() throws Exception {
        if (Shown.shell != null) return;
        Display.getDefault().syncExec(() -> Shown.shell = new Shell(Display.getDefault()));
        Field f = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        Field window = Editor3DWindow.class.getDeclaredField("window");
        window.setAccessible(true);
        window.set(null, ((sun.misc.Unsafe) f.get(null)).allocateInstance(Shown.class));
    }
}
