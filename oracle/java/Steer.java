import java.lang.reflect.Field;
import java.math.BigDecimal;
import java.util.List;
import java.util.Map;
import org.eclipse.swt.SWT;
import org.eclipse.swt.graphics.Point;
import org.eclipse.swt.widgets.Event;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector2f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.composite.Composite3D;
import org.nschmidt.ldparteditor.composite.Steered;
import org.nschmidt.ldparteditor.data.DatFile;
import org.nschmidt.ldparteditor.data.Vertex;
import org.nschmidt.ldparteditor.enumtype.Perspective;
import org.nschmidt.ldparteditor.helper.Manipulator;
import org.nschmidt.ldparteditor.helper.composite3d.MouseActions;
import org.nschmidt.ldparteditor.helper.composite3d.PerspectiveCalculator;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.AddToolItem;
import org.nschmidt.ldparteditor.state.KeyStateManager;
import org.nschmidt.ldparteditor.workbench.WorkbenchManager;

/** What the mouse does with a view: turning, moving and scaling it. The program's own code gets the events of a mouse. */
public final class Steer implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) { }
    @Override public void addReports(Map<String, Oracle.Report> reports) { reports.put("steer", Steer::steer); }

    private static final Map<String, Integer> BUTTONS = Map.of("middle", 2, "right", 3);
    private static final Map<String, Integer> KEYS = Map.of("shift", SWT.SHIFT, "ctrl", SWT.CTRL, "alt", SWT.ALT);
    /** Points of the part. Where they are on the screen says all about a view. */
    private static final float[][] SEEN = {{0, 0, 0}, {10, 0, 0}, {0, 10, 0}, {0, 0, 10}};

    /**
     * Does what the remarks of the file say, one after the other: {@code 0 // press middle 100 100 shift}, with
     * {@code move}, {@code release} and {@code twice} (a double click) like it, {@code wheel} (towards the user by so many notches),
     * {@code side}, {@code snap} (degrees), {@code begin} (adding a line, with a point), and the settings
     * {@code swap}, {@code drop} (what is begun, with the right button), {@code invert} and {@code lock}. {@code view} starts anew with a size.
     * The result has a line for each: where the points are, and whether the menu came and a point is begun.
     */
    private static String steer(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        Mouse mouse = null;
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) {
            String line = d.getDrawPerLineNoClone().getValue(n).toString().trim();
            if (!line.startsWith("0 // ")) continue;
            List<String> words = List.of(line.substring(5).split(" "));
            if (words.get(0).equals("view")) mouse = new Mouse(d, words);
            boolean asked = mouse.does(words);
            out.append(mouse.seen()).append(asked ? " menu" : "").append(d.getObjVertex1() != null ? " begun" : "").append('\n');
        }
        set(AddToolItem.class, null, "addingSomething", false);
        set(AddToolItem.class, null, "addingLines", false);
        return out.toString();
    }

    /** A mouse in a view of its own. */
    private static final class Mouse {
        private final DatFile file;
        private final Steered view = Oracle.blank(Steered.class);
        private final MouseActions actions = new MouseActions(view);

        private Mouse(DatFile d, List<String> size) throws Exception {
            file = d;
            view.size = new Point(Integer.parseInt(size.get(1)), Integer.parseInt(size.get(2)));
            for (Field f : Composite3D.class.getDeclaredFields()) {
                Class<?> type = f.getType();
                if (type == Matrix4f.class) set(Composite3D.class, view, f.getName(), new Matrix4f());
                if (type == Vector2f.class) set(Composite3D.class, view, f.getName(), new Vector2f());
                if (type == Vector4f.class) set(Composite3D.class, view, f.getName(), new Vector4f(0, 0, 0, 1));
            }
            set(Composite3D.class, view, "cursorSnapped3Dprecise", new BigDecimal[] {BigDecimal.ZERO, BigDecimal.ZERO, BigDecimal.ZERO});
            set(Composite3D.class, view, "viewportGenerator", new Vector4f[3]);
            set(Composite3D.class, view, "viewportOriginAxis", java.util.stream.Stream.generate(org.lwjgl.util.vector.Vector3f::new).limit(4).toArray(org.lwjgl.util.vector.Vector3f[]::new));
            set(Composite3D.class, view, "gridData", java.util.stream.Stream.generate(Vector4f::new).limit(8).toArray(Vector4f[]::new));
            set(Composite3D.class, view, "gridScale", 1f);
            set(Composite3D.class, view, "zNear", 1000000d);
            set(Composite3D.class, view, "zFar", 1000001d);
            set(Composite3D.class, view, "manipulator", new Manipulator());
            set(Composite3D.class, view, "keyboard", new KeyStateManager(view));
            set(Composite3D.class, view, "mnuViewAngles", Oracle.blank(Hand.NoMenu.class));
            set(Composite3D.class, view, "lockableDatFileReference", d);
            set(Composite3D.class, view, "perspective", new PerspectiveCalculator(view));
            view.frame = Oracle.blank(Steered.Frame.class);
            view.picture = Oracle.blank(Steered.Picture.class);
            view.renderer = new Hand.Renderer(view);
            d.setLastSelectedComposite(view);
            d.setObjVertex1(null);
            Editor3DWindow.renders.clear();
            var settings = WorkbenchManager.getUserSettingState();
            settings.setMouseButtonLayout(MouseActions.MOUSE_LAYOUT_DEFAULT);
            settings.setCancelAddViaMouse(false);
            settings.setInvertingWheelZoomDirection(false);
            set(AddToolItem.class, null, "addingSomething", false);
            set(AddToolItem.class, null, "addingLines", false);
            // One percent, from where every view starts.
            view.getPerspectiveCalculator().zoomReset();
            view.getPerspectiveCalculator().setPerspective(Perspective.FRONT);
            draw();
        }

        /** Answers whether that asked for the menu. */
        private boolean does(List<String> words) throws Exception {
            var settings = WorkbenchManager.getUserSettingState();
            PerspectiveCalculator perspective = view.getPerspectiveCalculator();
            boolean asked = false;
            switch (words.get(0)) {
                case "view" -> { }
                case "side" -> perspective.setPerspective(Perspective.valueOf(words.get(1)));
                case "press" -> actions.mouseDown(event(words, 2));
                case "move" -> actions.mouseMove(event(words, 1));
                // It asks where the pointer is on the screen to show the menu there, and there is no screen.
                case "release" -> { try { actions.mouseUp(event(words, 2)); } catch (java.awt.HeadlessException e) { asked = true; } }
                case "twice" -> actions.mouseDoubleClick(event(words, 1));
                case "wheel" -> {
                    // As the listener of Composite3D does it.
                    int count = Integer.parseInt(words.get(1));
                    for (int i = 0; i < Math.abs(count); i++)
                        if (count > 0 ^ settings.isInvertingWheelZoomDirection()) perspective.zoomIn(); else perspective.zoomOut();
                }
                case "snap" -> Manipulator.setSnap(BigDecimal.ONE, BigDecimal.ONE, new BigDecimal(words.get(1)), new BigDecimal("1.1"));
                case "begin" -> {
                    set(AddToolItem.class, null, "addingSomething", true);
                    set(AddToolItem.class, null, "addingLines", true);
                    Vertex point = new Vertex(BigDecimal.ZERO, BigDecimal.ZERO, BigDecimal.ZERO);
                    file.setObjVertex1(point);
                    file.setObjVertex2(point);
                }
                case "swap" -> settings.setMouseButtonLayout(MouseActions.MOUSE_LAYOUT_SWITCH_ROTATE_AND_TRANSLATE);
                case "drop" -> settings.setCancelAddViaMouse(true);
                case "invert" -> settings.setInvertingWheelZoomDirection(true);
                case "lock" -> perspective.setRotationLock(true);
                default -> throw new IllegalArgumentException("nothing does " + words);
            }
            draw();
            return asked;
        }

        private Event event(List<String> words, int at) {
            Event event = new Event();
            event.button = BUTTONS.getOrDefault(words.get(1), 0);
            event.x = Integer.parseInt(words.get(at));
            event.y = Integer.parseInt(words.get(at + 1));
            for (String key : KEYS.keySet()) {
                boolean isHeld = words.subList(at + 2, words.size()).contains(key);
                if (isHeld) event.stateMask |= KEYS.get(key);
                // The keyboard tells this when a key is pressed or let go.
                view.getKeys().setKeyState(KEYS.get(key), isHeld);
            }
            return event;
        }

        /** What the renderer does before it draws. */
        private void draw() {
            Matrix4f all = view.getPerspectiveCalculator().getRealViewport();
            view.getViewport().load(all);
            view.getViewportInverse().load(Matrix4f.invert(all, null));
        }

        private String seen() {
            StringBuilder out = new StringBuilder();
            for (float[] p : SEEN) {
                Vector4f at = view.getPerspectiveCalculator().getScreenCoordinatesFrom3D(p[0] * 1000f, p[1] * 1000f, p[2] * 1000f);
                out.append(out.isEmpty() ? "" : " ").append(at.x).append(' ').append(at.y);
            }
            return out.toString();
        }
    }

    private static void set(Class<?> type, Object of, String name, Object value) throws Exception { Hand.set(type, of, name, value); }
}
