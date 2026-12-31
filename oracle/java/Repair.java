import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.math.BigDecimal;
import java.util.*;
import java.util.concurrent.atomic.AtomicInteger;
import org.eclipse.swt.custom.StyledText;
import org.eclipse.swt.widgets.Composite;
import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.Label;
import org.eclipse.swt.widgets.Shell;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.dialog.direction.DirectionDialog;
import org.nschmidt.ldparteditor.enumtype.MergeTo;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.MiscToggleToolItem;
import org.nschmidt.ldparteditor.widget.NButton;

/** Tools that improve what is there. */
public final class Repair implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        Map<String, Oracle.Tool> own = new HashMap<>();
        own.put("unificator", (v, k) -> v.unificator(Oracle.fill(new UnificatorSettings(), k)));
        own.put("rectifier", (v, k) -> v.rectify(Oracle.fill(new RectifierSettings(), k), false, true));
        own.put("meshreduce", (v, k) -> v.meshReduce(0, Oracle.fill(new MeshReducerSettings(), k)));
        own.put("tjunction", (v, k) -> v.fixTjunctions(Oracle.fill(new TJunctionSettings(), k)));
        own.put("catmull", (v, k) -> v.subdivideCatmullClark(false));
        own.put("loop", (v, k) -> v.subdivideLoop(false));
        own.put("splitquads", (v, k) -> v.splitQuads(true));
        own.put("unrectifier", Repair::unrectify);
        own.put("splitlines", (v, k) -> {
            int parts = Integer.parseInt(k.getOrDefault("parts", "2"));
            // The new triangles, which are joined afterwards, get the first numbers of a block when all lines come before.
            var lines = Oracle.file(v).getDrawPerLineNoClone();
            count(-parts * (int) v.getSelectedLines().stream().filter(lines::containsValue).count());
            v.split(parts);
        });
        own.put("flip", Repair::flip);
        own.put("smooth", (v, k) -> {
            String axes = k.getOrDefault("axes", "XYZ");
            v.smooth(axes.contains("X"), axes.contains("Y"), axes.contains("Z"), new BigDecimal(k.getOrDefault("factor", "1")), Integer.parseInt(k.getOrDefault("times", "1")));
        });
        own.put("merge", (v, k) -> {
            if (k.containsKey("direction")) DirectionDialog.answer = Arrays.stream(k.get("direction").split(" ")).mapToDouble(Double::parseDouble).toArray();
            v.merge(MergeTo.valueOf(k.get("to")), false, k.containsKey("direction"));
        });
        own.put("condlinetoline", (v, k) -> v.condlineToLine());
        own.put("linetocondline", (v, k) -> v.lineToCondline());
        own.forEach((name, tool) -> tools.put(name, (v, k) -> { order(v, name.equals("rectifier")); tool.run(v, k); }));
    }

    /** More than any set of the jobs has room for. */
    private static final int BLOCK = 16384;

    private static Object get(Object of, String name) throws Exception {
        for (Class<?> c = of.getClass(); c != null; c = c.getSuperclass())
            for (Field f : c.getDeclaredFields())
                if (f.getName().equals(name)) { f.setAccessible(true); return f.get(of); }
        throw new NoSuchFieldException(name);
    }

    /**
     * The original goes through sets in the order of running numbers, which depend on everything that was opened before.
     * This numbers the content of the file anew: surfaces, everything else, then the content of used files, each in the
     * order of the lines. So its tools go through surfaces in this order, too. Mixed, selected surfaces go first;
     * otherwise triangles and quads each begin at a number at which every set begins again.
     */
    private static void order(VertexManager v, boolean mixed) throws Exception {
        DatFile file = Oracle.file(v);
        List<GData> own = new ArrayList<>();
        for (int n = 1; file.getDrawPerLineNoClone().containsKey(n); n++) own.add(file.getDrawPerLineNoClone().getValue(n));
        Set<GData> known = Collections.newSetFromMap(new IdentityHashMap<>());
        known.addAll(own);
        Map<GData, Integer> block = new IdentityHashMap<>();
        for (GData g : own) block.put(g, g.type() != 3 && g.type() != 4 ? 2 : !mixed && g.type() == 4 ? 1 : 0);
        own.sort(Comparator.comparing((GData g) -> block.get(g)).thenComparing(g -> mixed && !v.getSelectedData().contains(g)));
        List<GData> inside = new ArrayList<>();
        for (Object g : ((Map<?, ?>) get(v, "lineLinkedToVertices")).keySet()) if (known.add((GData) g)) inside.add((GData) g);
        inside.sort(null);
        own.addAll(inside);
        // Everything is taken out while the numbers still fit and put back when they have changed.
        List<Runnable> refill = new ArrayList<>();
        for (Class<?> c = v.getClass(); c != Object.class; c = c.getSuperclass())
            for (Field f : c.getDeclaredFields())
                if (!Modifier.isStatic(f.getModifiers())) { f.setAccessible(true); empty(f.get(v), refill); }
        empty(get(file.getDrawPerLineNoClone(), "keyToValue"), refill);
        empty(get(file.getDrawPerLineNoClone(), "valueToKey"), refill);
        Field id = GData.class.getDeclaredField("id");
        id.setAccessible(true);
        int[] next = {0, BLOCK, 2 * BLOCK};
        for (GData g : own) id.setInt(g, next[block.getOrDefault(g, 2)]++);
        count(0);
        refill.forEach(Runnable::run);
    }

    /** What is made from now on gets numbers from here on, seen from a number at which every set begins again. */
    private static void count(int from) throws Exception {
        Field next = GData.class.getDeclaredField("id_counter");
        next.setAccessible(true);
        ((AtomicInteger) next.get(null)).set(3 * BLOCK + from);
    }

    @SuppressWarnings("unchecked")
    private static void empty(Object container, List<Runnable> refill) {
        if (container instanceof Map<?, ?>) {
            var map = (Map<Object, Object>) container;
            var list = new ArrayList<Map.Entry<Object, Object>>();
            for (var e : map.entrySet()) list.add(new AbstractMap.SimpleEntry<>(e.getKey(), e.getValue()));
            for (var e : list) if (e.getValue() instanceof Set<?>) empty(e.getValue(), refill);
            map.clear();
            refill.add(() -> list.forEach(e -> map.put(e.getKey(), e.getValue())));
        } else if (container instanceof Set<?>) {
            var set = (Set<Object>) container;
            var list = new ArrayList<Object>(set);
            set.clear();
            refill.add(() -> list.forEach(set::add));
        }
    }

    /** It asks the window whether neighbours move and writes to its status bar, which only answer in its thread. */
    private static void flip(VertexManager v, Map<String, String> k) throws Exception {
        Field button = MiscToggleToolItem.class.getDeclaredField("btnMoveAdjacentDataPtr");
        Field status = Class.forName("org.nschmidt.ldparteditor.shell.editor3d.Editor3DDesign").getDeclaredField("status");
        button.setAccessible(true);
        status.setAccessible(true);
        NButton[] place = (NButton[]) button.get(null);
        Display.getDefault().syncExec(() -> {
            Shell shell = new Shell(Display.getDefault());
            place[0] = new NButton(shell, 0);
            var bar = new Composite(shell, 0);
            new Label(bar, 0);
            try { status.set(null, bar); } catch (IllegalAccessException e) { throw new IllegalStateException(e); }
            v.flipSelection();
            shell.dispose();
        });
    }

    /** The editor's text goes back into the file after each step, as its window does it. */
    private static void unrectify(VertexManager v, Map<String, String> k) throws Exception {
        DatFile file = Oracle.file(v);
        for (boolean split : "false".equals(k.get("split")) ? new boolean[] {false} : new boolean[] {false, true}) {
            String[] text = {file.getText()};
            Display.getDefault().syncExec(() -> {
                Shell shell = new Shell(Display.getDefault());
                StyledText editor = new StyledText(shell, 0);
                editor.setText(text[0]);
                Unrectifier.splitAllIntoTriangles(editor, file, split);
                text[0] = editor.getText();
                shell.dispose();
            });
            Project.getUnsavedFiles().add(file);
            file.setText(text[0]);
            file.parseForData(false);
        }
    }
}
