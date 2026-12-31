import java.math.BigDecimal;
import java.util.Map;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;

/** Tools that move, turn, stretch, round, colour and extrude what is selected. */
public final class Place implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        tools.put("set", (v, k) -> { v.selectObjectVertices(); transform(v, k, TransformationMode.SET, "0"); });
        tools.put("translate", (v, k) -> transform(v, k, TransformationMode.TRANSLATE, "0"));
        tools.put("rotate", (v, k) -> transform(v, k, TransformationMode.ROTATE, "0"));
        tools.put("scale", (v, k) -> transform(v, k, TransformationMode.SCALE, "1"));
        tools.put("swap", Place::swap);
        tools.put("round", (v, k) -> v.roundSelection(whole(k, "coordinates", 3), whole(k, "matrices", 5), yes(k, "adjacent"), true, on(k, "X"), on(k, "Y"), on(k, "Z")));
        tools.put("winding", (v, k) -> v.windingChangeSelection(true));
        tools.put("colour", (v, k) -> {
            int code = whole(k, "code", 16);
            if (code < 0) v.colourChangeSelection(-1, .2f, .4f, .6f, 1f, true); else paint(v, code);
        });
        tools.put("ytruder", (v, k) -> v.yTruder(Oracle.fill(new YTruderSettings(), k)));
        tools.put("decolour", (v, k) -> {
            // What the button does, which can't be pressed without its window.
            v.selectAll(new SelectorSettings(), true);
            v.getSelectedLines().clear();
            v.getSelectedCondlines().clear();
            paint(v, 16);
            v.clearSelection();
            v.selectAll(new SelectorSettings(), true);
            v.getSelectedTriangles().clear();
            v.getSelectedQuads().clear();
            v.getSelectedSubfiles().clear();
            paint(v, 24);
        });
        tools.put("align", (v, k) -> {
            moveAdjacent(k);
            var axis = AlignAndDistribute.valueOf(k.get("side"));
            switch (k.get("what")) {
                case "align" -> AlignAndDistribute.align(axis);
                case "distribute" -> AlignAndDistribute.distribute(axis);
                default -> AlignAndDistribute.distributeEqually(axis);
            }
        });
        tools.put("slant", (v, k) -> {
            // The original keeps the ends of coloured lines as soon as something is noted for undo while they are selected.
            var projector = Class.forName("org.nschmidt.ldparteditor.data.VM28SlantingMatrixProjector");
            moveAdjacent(k);
            v.resetSlantingMatrixProjector();
            int axes = 0, mode = 0;
            for (String axis : new String[] {"x", "y", "z"}) {
                if (!k.containsKey(axis)) { mode = axis.equals("x") ? 3 : axis.equals("y") ? 2 : 1; continue; }
                String[] w = k.get(axis).split(" ");
                Vertex[] ends = new Vertex[2];
                for (int i = 0; i < 2; i++) ends[i] = new Vertex(new BigDecimal(w[3 * i]), new BigDecimal(w[3 * i + 1]), new BigDecimal(w[3 * i + 2]));
                set(projector, "axis" + ++axes, ends);
            }
            set(projector, "axisSelectionMode", mode);
            var settings = new SlantingMatrixProjectorSettings();
            settings.setMovingOriginToAxisCenter(!"false".equals(k.get("centre")));
            settings.setResettingSubfileTransformation(!"false".equals(k.get("reset")));
            v.projectWithSlantingMatrix(settings);
        });
    }

    private static void paint(VertexManager v, int code) {
        GColour c = LDConfig.getColour(code);
        v.colourChangeSelection(code, c.getR(), c.getG(), c.getB(), c.getA(), true);
    }
    /** Some tools don't get it as a setting but look at the switch of the window. */
    private static void moveAdjacent(Map<String, String> k) throws Exception {
        set(org.nschmidt.ldparteditor.shell.editor3d.toolitem.MiscToggleToolItem.class, "movingAdjacentData", yes(k, "adjacent"));
    }
    private static void set(Class<?> of, String name, Object value) throws Exception {
        var field = of.getDeclaredField(name);
        field.setAccessible(true);
        field.set(null, value);
    }
    private static BigDecimal number(Map<String, String> k, String key, String usual) { return new BigDecimal(k.getOrDefault(key, usual)); }
    private static int whole(Map<String, String> k, String key, int usual) { return Integer.parseInt(k.getOrDefault(key, "" + usual)); }
    private static boolean yes(Map<String, String> k, String key) { return "true".equals(k.get(key)); }
    /** Whether an axis takes part, usually yes. */
    private static boolean on(Map<String, String> k, String axis) { return k.getOrDefault("axes", "XYZ").contains(axis); }
    private static ManipulatorScope scope(Map<String, String> k) { return yes(k, "local") ? ManipulatorScope.LOCAL : ManipulatorScope.GLOBAL; }

    private static void transform(VertexManager v, Map<String, String> k, TransformationMode mode, String usual) {
        Vertex by = new Vertex(number(k, "x", usual), number(k, "y", usual), number(k, "z", usual));
        Vertex pivot = new Vertex(number(k, "px", "0"), number(k, "py", "0"), number(k, "pz", "0"));
        for (int i = 0; i < whole(k, "times", 1); i++) {
            if (yes(k, "copy")) { v.copy(); v.paste(null); }
            v.setXyzOrTranslateOrTransform(by, pivot, mode, on(k, "X"), on(k, "Y"), on(k, "Z"), yes(k, "adjacent") && !yes(k, "copy"), true, scope(k));
        }
    }

    private static void swap(VertexManager v, Map<String, String> k) throws Exception {
        v.selectObjectVertices();
        BigDecimal o = BigDecimal.ONE, n = BigDecimal.ZERO;
        Matrix m = switch (k.getOrDefault("pair", "XY")) {
            case "XY" -> new Matrix(n, o, n, n, o, n, n, n, n, n, o, n, n, n, n, o);
            case "XZ" -> new Matrix(n, n, o, n, n, o, n, n, o, n, n, n, n, n, n, o);
            default -> new Matrix(o, n, n, n, n, n, o, n, n, o, n, n, n, n, n, o);
        };
        if (yes(k, "local")) {
            var handle = Oracle.file(v).getLastSelectedComposite().getManipulator();
            Matrix turn = handle.getAccurateRotation();
            BigDecimal[] p = handle.getAccuratePosition();
            Matrix id = View.ACCURATE_ID;
            Matrix local = Matrix.mul(turn.invert().transpose(), id.translate(new BigDecimal[] {p[0].negate(), p[1].negate(), p[2].negate()}));
            local = Matrix.mul(turn.transpose(), Matrix.mul(m, local));
            m = Matrix.mul(id.translate(new BigDecimal[] {p[0], p[1], p[2]}), local);
        }
        if (yes(k, "copy")) { v.copy(); v.paste(null); }
        v.transformSelection(m, null, yes(k, "adjacent") && !yes(k, "copy"), true);
    }
}
