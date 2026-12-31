import java.lang.reflect.Field;
import java.math.BigDecimal;
import java.util.Map;
import org.eclipse.swt.widgets.Menu;
import org.eclipse.swt.widgets.MenuItem;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.composite.Composite3D;
import org.nschmidt.ldparteditor.composite.Pointed;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.Manipulator;
import org.nschmidt.ldparteditor.helper.composite3d.MouseActions;
import org.nschmidt.ldparteditor.helper.composite3d.PerspectiveCalculator;
import org.nschmidt.ldparteditor.opengl.OpenGLRenderer;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.*;
import org.nschmidt.ldparteditor.state.KeyStateManager;
import org.nschmidt.ldparteditor.workbench.WorkbenchManager;

/** What is done by hand in a view: moving with the handles and arrow keys, adding, copying, deleting, typing numbers. */
public final class Hand implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        tools.put("handles", Hand::handles);
        tools.put("onto-handles", (v, k) -> { view(v); ManipulatorToolItem.mntmManipulatorSubfileTo(yes(k, "unscaled")); });
        tools.put("step", Hand::step);
        tools.put("add", Hand::add);
        tools.put("press", Hand::press);
        tools.put("paste", (v, k) -> { v.copy(); v.paste(null); });
        tools.put("delete", (v, k) -> v.delete(yes(k, "adjacent"), true));
        tools.put("fields", Hand::fields);
    }

    /** The only view there is. */
    static class Renderer extends OpenGLRenderer {
        Renderer(Composite3D view) { super(view); }
        @Override public Composite3D getC3D() { return c3d; }
        @Override public void stop() { }
        @Override public void dispose() { }
        @Override public void init() { }
        @Override public void drawScene() { }
    }

    static class NoMenu extends Menu {
        NoMenu() { super((Menu) null); }
        @Override public MenuItem[] getItems() { return new MenuItem[0]; }
    }

    /** Doesn't care about the rest of the screen. */
    static class Still extends PerspectiveCalculator {
        Still(Composite3D view) { super(view); }
        @Override public void calculateOriginData() { }
    }

    private static boolean yes(Map<String, String> k, String key) { return "true".equals(k.get(key)); }

    private static BigDecimal[] numbers(String text) {
        return java.util.Arrays.stream(text.trim().split("[ ;]+")).map(BigDecimal::new).toArray(BigDecimal[]::new);
    }

    static void set(Class<?> type, Object of, String name, Object value) throws Exception {
        Field f = type.getDeclaredField(name);
        f.setAccessible(true);
        f.set(of, value);
    }

    /** Opens the file in the view that {@link Oracle} prepared, and makes its rough numbers fit the exact ones. */
    private static Composite3D view(VertexManager v) throws Exception {
        DatFile d = Oracle.file(v);
        Composite3D view = d.getLastSelectedComposite();
        set(Composite3D.class, view, "lockableDatFileReference", d);
        set(Composite3D.class, view, "mnuViewAngles", Oracle.blank(NoMenu.class));
        set(Composite3D.class, view, "perspective", new Still(view));
        Project.setFileToEdit(d);
        Editor3DWindow.renders.clear();
        Editor3DWindow.renders.add(new Renderer(view));
        Manipulator m = view.getManipulator();
        rough(m.getPosition(), m.getAccuratePosition(), 1000f);
        rough(m.getXaxis(), m.getAccurateXaxis(), 1f);
        rough(m.getYaxis(), m.getAccurateYaxis(), 1f);
        rough(m.getZaxis(), m.getAccurateZaxis(), 1f);
        return view;
    }

    private static void rough(Vector4f rough, BigDecimal[] exact, float scale) {
        rough.set(exact[0].floatValue() * scale, exact[1].floatValue() * scale, exact[2].floatValue() * scale, 1f);
    }

    /** Puts the handles {@code to} something. For {@code view} the result is where the view is then, and how it is turned. */
    private static void handles(VertexManager v, Map<String, String> k) throws Exception {
        Composite3D view = view(v);
        switch (k.get("to")) {
            case "middle" -> ManipulatorToolItem.mntmManipulatorToAverage();
            case "point" -> ManipulatorToolItem.mntmManipulatorToVertex();
            case "edge" -> ManipulatorToolItem.mntmManipulatorToEdge();
            case "face" -> ManipulatorToolItem.mntmManipulatorToSurface();
            case "like-point" -> ManipulatorToolItem.mntmManipulatorToVertexNormal();
            case "like-edge" -> ManipulatorToolItem.mntmManipulatorToEdgeNormal();
            case "like-face" -> ManipulatorToolItem.mntmManipulatorToSurfaceNormal();
            case "toward-point" -> ManipulatorToolItem.mntmManipulatorToVertexPosition();
            case "subpart" -> ManipulatorToolItem.mntmManipulatorToSubfile();
            case "view" -> {
                ManipulatorToolItem.mntmManipulatorCameraToPos();
                Matrix4f turn = view.getRotation(), shift = view.getTranslation();
                Manipulator m = view.getManipulator();
                m.setAccuratePosition(exact(-shift.m30 / 1000f), exact(-shift.m31 / 1000f), exact(-shift.m32 / 1000f));
                m.setAccurateXaxis(exact(turn.m00), exact(turn.m10), exact(turn.m20));
                m.setAccurateYaxis(exact(turn.m01), exact(turn.m11), exact(turn.m21));
                m.setAccurateZaxis(exact(turn.m02), exact(turn.m12), exact(turn.m22));
            }
            default -> throw new IllegalArgumentException("no place " + k.get("to"));
        }
    }

    private static BigDecimal exact(float number) { return new BigDecimal(number); }

    /** An arrow key: {@code act}, {@code axes}, {@code back}, {@code global}, {@code copy}, {@code adjacent}, {@code times}, {@code snap=Y XZ ANGLE FACTOR}. */
    private static void step(VertexManager v, Map<String, String> k) throws Exception {
        Composite3D view = view(v);
        BigDecimal[] snap = numbers(k.getOrDefault("snap", "1 1 22.5 1.1"));
        Manipulator.setSnap(snap[0], snap[1], snap[2], snap[3]);
        WorkingMode act = WorkingMode.valueOf(k.get("act"));
        ManipulatorAxisMode axes = ManipulatorAxisMode.valueOf(k.get("axes"));
        ManipulatorScope scope = yes(k, "global") ? ManipulatorScope.GLOBAL : ManipulatorScope.LOCAL;
        set(MiscToggleToolItem.class, null, "movingAdjacentData", yes(k, "adjacent") && !yes(k, "copy"));
        for (int i = 0; i < Integer.parseInt(k.getOrDefault("times", "1")); i++) {
            if (yes(k, "copy")) { v.copy(); v.paste(null); }
            if (yes(k, "back")) view.getManipulator().smallDecrement(act, axes, scope, view);
            else view.getManipulator().smallIncrement(act, axes, scope, view);
            view.getManipulator().applyTranslation(view);
        }
    }

    /** Adds a {@code kind} through the points {@code at}, with {@code colour}, {@code turned} and {@code invalid}. */
    private static void add(VertexManager v, Map<String, String> k) throws Exception {
        Composite3D view = view(v);
        BigDecimal[] n = numbers(k.get("at"));
        Vertex[] p = new Vertex[n.length / 3];
        for (int i = 0; i < p.length; i++) p[i] = new Vertex(n[3 * i], n[3 * i + 1], n[3 * i + 2]);
        ColourToolItem.setLastUsedColour(LDConfig.getColour(Integer.parseInt(k.getOrDefault("colour", "16"))));
        set(MiscToggleToolItem.class, null, "bfcToggle", yes(k, "turned"));
        WorkbenchManager.getUserSettingState().setAllowInvalidShapes(yes(k, "invalid"));
        switch (k.get("kind")) {
            case "point" -> Oracle.file(v).addToTailOrInsertAfterCursor(v.addVertex(p[0]));
            case "line" -> v.addLine(p[0], p[1]);
            case "distance" -> v.addDistance(p[0], p[1]);
            case "triangle" -> v.addTriangle(p[0], p[1], p[2], view);
            case "angle" -> v.addProtractor(p[0], p[1], p[2], view);
            case "quad" -> v.addQuad(p[0], p[1], p[2], p[3], view);
            case "conditional" -> v.addCondline(p[0], p[1], p[2], p[3]);
            default -> throw new IllegalArgumentException("no kind " + k.get("kind"));
        }
    }

    /** Answers where points are on the screen. */
    static class Shown extends PerspectiveCalculator {
        final float scale;
        Shown(float scale) { super(null); this.scale = scale; }
        @Override public Vector4f getScreenCoordinatesFrom3D(float x, float y, float z) { return new Vector4f(x / 1000 * scale, y / 1000 * scale, 0, 1); }
        @Override public Vector4f get3DCoordinatesFromScreen(int x, int y) { return new Vector4f(0, 0, 0, 1); }
    }

    /**
     * Draws a rectangle {@code from=X Y} {@code to=X Y} around points, seen from the front, while a {@code kind} is
     * added. Points nearer than {@code pixels} count as one, with {@code scale} pixels for a unit, and so do those nearer
     * than {@code apart}.
     */
    private static void press(VertexManager v, Map<String, String> k) throws Exception {
        view(v);
        float[] from = {numbers(k.get("from"))[0].floatValue() * 1000, numbers(k.get("from"))[1].floatValue() * 1000};
        float[] to = {numbers(k.get("to"))[0].floatValue() * 1000, numbers(k.get("to"))[1].floatValue() * 1000};
        Pointed c = Oracle.blank(Pointed.class);
        c.keys = Oracle.blank(KeyStateManager.class);
        c.start = new Vector4f(from[0], from[1], -10_000_000, 1);
        c.width = new Vector4f(to[0] - from[0], 0, 0, 1);
        c.height = new Vector4f(0, to[1] - from[1], 0, 1);
        c.turn = new Matrix4f();
        c.turn.m00 = c.turn.m22 = -1;
        c.zoom = .01f;
        c.through = c.controls = true;
        c.released = new Shown(Float.parseFloat(k.get("scale")));
        set(Composite3D.class, c, "lockableDatFileReference", Oracle.file(v));
        set(Composite3D.class, c, "viewportMatrix", c.turn);
        set(Composite3D.class, c, "manipulator", new Manipulator());
        set(Composite3D.class, c, "oldMousePosition", new org.lwjgl.util.vector.Vector2f(-1000, -1000));
        var settings = WorkbenchManager.getUserSettingState();
        settings.setAllowInvalidShapes(false);
        settings.setFuzziness2D(Integer.parseInt(k.getOrDefault("pixels", "7")));
        settings.setFuzziness3D(new BigDecimal(k.getOrDefault("apart", ".001")));
        ColourToolItem.setLastUsedColour(LDConfig.getColour(16));
        set(MiscToggleToolItem.class, null, "bfcToggle", false);
        Map<String, String> kinds = Map.of("line", "addingLines", "triangle", "addingTriangles", "quad", "addingQuads", "conditional", "addingCondlines", "distance", "addingDistance", "angle", "addingProtractor");
        for (String flag : kinds.values()) set(AddToolItem.class, null, flag, flag.equals(kinds.get(k.get("kind"))));
        set(AddToolItem.class, null, "addingSomething", true);
        try {
            var event = new org.eclipse.swt.widgets.Event();
            event.button = 1;
            new MouseActions(c).mouseUp(event);
        } finally {
            set(AddToolItem.class, null, "addingSomething", false);
        }
    }

    /**
     * Types numbers for a {@code line}, or for one that is only written {@code with} this job: all its coordinates ({@code numbers}), or the {@code angle} (with {@code locked})
     * or {@code length} of a measurement.
     */
    private static void fields(VertexManager v, Map<String, String> k) throws Exception {
        if (k.containsKey("with")) v.addParsedLine(k.get("with"));
        var lines = Oracle.file(v).getDrawPerLineNoClone();
        GData line = lines.getValue(k.containsKey("with") ? lines.size() : Integer.parseInt(k.get("line")));
        v.setSelectedLine(line);
        v.setSelectedItemIndex(0);
        BigDecimal[] n = numbers(k.getOrDefault("numbers", "0 0 0 0 0 0 0 0 0 0 0 0"));
        BigDecimal[] last = null;
        if (k.containsKey("angle")) last = ProtractorHelper.changeAngle(Double.parseDouble(k.get("angle")), (GData3) line, yes(k, "locked"));
        else if (k.containsKey("length")) last = line instanceof GData3 t ? ProtractorHelper.changeLength(new BigDecimal(k.get("length")), t)
            : ProtractorHelper.changeLength(new BigDecimal(k.get("length")), (GData2) line);
        if (last != null) {
            // After "0 !LPE KIND COLOUR".
            BigDecimal[] own = numbers(line.toString().trim().split("\\s+", 5)[4]);
            for (int i = 0; i < n.length; i++) n[i] = i < own.length - 3 ? own[i] : last[i % 3];
        }
        v.updateSelectedLine(n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8], n[9], n[10], n[11], yes(k, "adjacent"));
    }
}
