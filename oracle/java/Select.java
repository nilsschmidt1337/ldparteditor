import java.lang.reflect.Field;
import java.math.BigDecimal;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import org.eclipse.swt.widgets.Event;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.composite.Pointed;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.*;
import org.nschmidt.ldparteditor.state.KeyStateManager;

/** Selecting and hiding. What comes out is the selection, so all jobs have {@code result=selection}. */
final class Select implements Oracle.Group {
    private static final Set<String> OWN_KEYS = Set.of("turn", "from", "to", "aim", "ctrl", "alt", "through", "controls", "adjacent");

    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        tools.put("select-none", (v, k) -> v.clearSelection());
        tools.put("select-all", (v, k) -> v.selectAll(settings(k), true));
        tools.put("select-shown", (v, k) -> v.selectAll(settings(k), false));
        tools.put("select-inverse", (v, k) -> v.selectInverse(settings(k)));
        tools.put("select-colours", (v, k) -> v.selectAllWithSameColours(settings(k), true));
        tools.put("select-shown-colours", (v, k) -> v.selectAllWithSameColours(settings(k), false));
        tools.put("select-grown", (v, k) -> v.selectorSilent(settings(k)));
        tools.put("select-isolated", (v, k) -> v.selectIsolatedVertices());
        tools.put("select-point", (v, k) -> {
            Vertex p = new Vertex(new BigDecimal(k.getOrDefault("x", "0")), new BigDecimal(k.getOrDefault("y", "0")), new BigDecimal(k.getOrDefault("z", "0")));
            if (v.getVertices().contains(p)) v.getSelectedVertices().add(p);
        });
        tools.put("select-pick", Select::pick);
        // What is hidden after hiding, and after hiding and showing something again.
        tools.put("select-hidden", (v, k) -> report(v, k, v::hideSelection));
        tools.put("select-showed", (v, k) -> report(v, k, v::showSelection));
        tools.put("select-showed-all", (v, k) -> report(v, k, v::showAll));
        // A click selects the points of a file with it.
        tools.replaceAll((name, tool) -> !name.startsWith("select-") ? tool : (v, k) -> {
            for (GData1 file : Set.copyOf(v.getSelectedSubfiles())) v.addSubfileToSelection(file);
            tool.run(v, k);
        });
    }

    private static SelectorSettings settings(Map<String, String> keys) throws Exception {
        Map<String, String> others = new HashMap<>(keys);
        others.keySet().removeAll(OWN_KEYS);
        return Oracle.fill(new SelectorSettings(), others);
    }

    /** Selects all that is hidden after a step. */
    private static void report(VertexManager v, Map<String, String> keys, Runnable step) throws Exception {
        step.run();
        SelectorSettings hidden = settings(keys);
        hidden.setHidden(true);
        v.selectorSilent(hidden);
        v.getSelectedVertices().addAll(v.getHiddenVertices());
    }

    private static void set(Class<?> type, Object of, String name, Object value) throws Exception {
        Field f = type.getDeclaredField(name);
        f.setAccessible(true);
        f.set(of, value);
    }

    /** Answers where the pointer was let go. */
    static class Released extends PerspectiveCalculator {
        Vector4f at;
        Released() { super(null); }
        @Override public Vector4f get3DCoordinatesFromScreen(int x, int y) { return new Vector4f(at); }
    }

    /**
     * A click or a rectangle: {@code turn=YAW,PITCH}, {@code from=RIGHT,DOWN} and {@code to=RIGHT,DOWN} in units from
     * the origin, {@code aim}, {@code ctrl}, {@code alt}, {@code through}, {@code controls}, {@code adjacent}.
     */
    private static void pick(VertexManager v, Map<String, String> k) throws Exception {
        double[] view = numbers(k.getOrDefault("turn", "0,0")), from = numbers(k.get("from")), to = numbers(k.getOrDefault("to", k.get("from")));
        double y = Math.toRadians(view[0]), p = Math.toRadians(view[1]);
        double sy = Math.sin(y), cy = Math.cos(y), sp = Math.sin(p), cp = Math.cos(p);
        double[] right = {cy, 0, -sy}, down = {-sy * sp, cp, -cy * sp}, near = {-sy * cp, -sp, -cy * cp};
        Pointed c = Oracle.blank(Pointed.class);
        c.keys = Oracle.blank(KeyStateManager.class);
        set(KeyStateManager.class, c.keys, "ctrlPressed", "true".equals(k.get("ctrl")));
        set(KeyStateManager.class, c.keys, "altPressed", "true".equals(k.get("alt")));
        c.start = sum(right, from[0], down, from[1], near, 10000);
        c.width = sum(right, to[0] - from[0], down, 0, near, 0);
        c.height = sum(right, 0, down, to[1] - from[1], near, 0);
        c.turn = new Matrix4f();
        double[][] rows = {right, {-down[0], -down[1], -down[2]}, near};
        c.turn.m00 = (float) rows[0][0]; c.turn.m10 = (float) rows[0][1]; c.turn.m20 = (float) rows[0][2];
        c.turn.m01 = (float) rows[1][0]; c.turn.m11 = (float) rows[1][1]; c.turn.m21 = (float) rows[1][2];
        c.turn.m02 = (float) rows[2][0]; c.turn.m12 = (float) rows[2][1]; c.turn.m22 = (float) rows[2][2];
        // It takes what is nearer than 1/100 unit.
        c.zoom = .01f;
        c.through = "true".equals(k.get("through"));
        c.controls = "true".equals(k.get("controls"));
        Released released = Oracle.blank(Released.class);
        released.at = sum(right, to[0], down, to[1], near, 10000);
        c.released = released;
        String aim = k.getOrDefault("aim", "points");
        set(MiscToggleToolItem.class, null, "movingAdjacentData", "true".equals(k.get("adjacent")));
        set(WorkingTypeToolItem.class, null, "workingType", aim.equals("points") ? ObjectMode.VERTICES : aim.equals("edges") ? ObjectMode.LINES : aim.equals("faces") ? ObjectMode.FACES : ObjectMode.SUBFILES);
        SelectorSettings kinds = settings(k);
        switch (aim) {
            case "points" -> v.selectVertices(c, false, false);
            case "edges" -> v.selectLines(c, kinds);
            case "faces" -> v.selectFaces(c, new Event(), kinds);
            default -> v.selectSubfiles(c, new Event());
        }
    }

    private static double[] numbers(String text) {
        return java.util.Arrays.stream(text.split(",")).mapToDouble(Double::parseDouble).toArray();
    }

    /** In thousandths of a unit, as the original counts. */
    private static Vector4f sum(double[] a, double x, double[] b, double y, double[] c, double z) {
        double[] r = new double[3];
        for (int i = 0; i < 3; i++) r[i] = (a[i] * x + b[i] * y + c[i] * z) * 1000;
        return new Vector4f((float) r[0], (float) r[1], (float) r[2], 1f);
    }
}
