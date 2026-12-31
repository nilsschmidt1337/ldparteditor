import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.math.BigDecimal;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.MessageBox;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.workbench.*;

/**
 * Runs tools of the original LDPartEditor without its window, so the new editor's results can be compared.
 *
 * Reads one job per line from standard input: {@code <input file> TAB <output file> TAB <tool> TAB <key>=<value> ...}
 * and answers each with {@code ok|failed TAB <milliseconds> TAB <messages the original would have shown>}.
 * These keys count for every tool; every other key is a setter of the tool's settings object, without "set", such as
 * {@code af=5}:
 * <ul>
 * <li>{@code select}: {@code all} (default), {@code none} or line numbers such as {@code 3,7-9}. {@code 3#4} is shape 4 (from 0)
 * of the file in line 3;
 * <li>{@code hide}: lines to hide before, with their points;
 * <li>{@code points}: points to select as well, such as {@code 1 0 0;0 2 0}, the last one last;
 * <li>{@code view}: from where the part is seen, as the nine numbers of the view's rotation;
 * <li>{@code handle}: where the manipulator is, as three numbers and its three axes;
 * <li>{@code result}: what to write instead of the text: {@code selection}, {@code bodies} for the selected solids only, or {@code handle} for the manipulator as a
 * line of type 1.
 * </ul>
 * The tools are in the classes named in {@link #GROUPS}; a class that isn't there is left out.
 */
public final class Oracle {
    interface Tool { void run(VertexManager v, Map<String, String> keys) throws Exception; }
    /** Tools that belong together. */
    interface Group {
        void addTo(Map<String, Tool> tools);
        default void addReports(Map<String, Report> reports) { }
    }
    private static final String[] GROUPS = {"Place", "Repair", "Cut", "Make", "Solids", "Select", "Hand", "Views", "Steer"};
    private static final Map<String, Tool> TOOLS = new HashMap<>();
    /** Reports about a file instead of changing it. */
    interface Report { String make(DatFile d) throws Exception; }
    private static final Map<String, Report> REPORTS = new HashMap<>(Map.of("flatten", Oracle::flatten, "problems", Oracle::problems));
    static {
        TOOLS.put("none", (v, k) -> { });
        TOOLS.put("edger2", (v, k) -> v.addEdges(fill(new Edger2Settings(), k)));
        TOOLS.put("unificator", (v, k) -> v.unificator(fill(new UnificatorSettings(), k)));
        TOOLS.put("rectifier", (v, k) -> v.rectify(fill(new RectifierSettings(), k), false, true));
        TOOLS.put("isecalc", (v, k) -> v.isecalc(fill(new IsecalcSettings(), k)));
        TOOLS.put("intersector", (v, k) -> v.intersector(fill(new IntersectorSettings(), k), false));
        TOOLS.put("meshreduce", (v, k) -> v.meshReduce(0, fill(new MeshReducerSettings(), k)));
        TOOLS.put("tjunction", (v, k) -> v.fixTjunctions(fill(new TJunctionSettings(), k)));
        TOOLS.put("catmull", (v, k) -> v.subdivideCatmullClark(false));
        TOOLS.put("loop", (v, k) -> v.subdivideLoop(false));
        for (String name : GROUPS) {
            try {
                Group group = (Group) Class.forName(name).getDeclaredConstructor().newInstance();
                group.addTo(TOOLS);
                group.addReports(REPORTS);
            } catch (ClassNotFoundException e) {
                // Not built yet.
            } catch (ReflectiveOperationException e) {
                throw new ExceptionInInitializerError(e);
            }
        }
    }

    /** Every shape of the file and of all files in it, one per line, without anything else. */
    private static String flatten(DatFile d) throws Exception {
        Class<?> inliner = Class.forName("org.nschmidt.ldparteditor.helper.compositetext.Inliner");
        for (String flag : new String[] {"recursively", "noComment"}) {
            Field f = inliner.getDeclaredField(flag);
            f.setAccessible(true);
            f.setBoolean(null, true);
        }
        StringBuilder out = new StringBuilder();
        BFC facing = BFC.NOCERTIFY;
        boolean inverted = false;
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) {
            GData g = d.getDrawPerLineNoClone().getValue(n);
            if (g.type() == 6) {
                BFC t = ((GDataBFC) g).getType();
                if (t == BFC.INVERTNEXT) inverted = true;
                else facing = t == BFC.CCW ? BFC.CCW_CLIP : t == BFC.CW ? BFC.CW_CLIP : t;
                continue;
            }
            if (g.type() == 0 && g.toString().isBlank()) continue;
            BFC seen = !inverted ? facing : facing == BFC.CCW_CLIP ? BFC.CW_CLIP : facing == BFC.CW_CLIP ? BFC.CCW_CLIP : facing;
            inverted = false;
            String text = g.type() == 1 ? g.inlinedString(seen, LDConfig.getColour16()) : g.toString();
            for (String line : text.split("<br>")) if (line.matches("(0 !LPE VERTEX|[2-5]) .*")) out.append(line).append('\n');
        }
        return out.toString();
    }

    /** What the editor lists as problems: line, kind, code and message. */
    static String problems(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        int n = 0;
        for (String line : Files.readAllLines(Path.of(d.getOldName()))) {
            n++;
            if (line.isBlank()) continue;
            var found = org.nschmidt.ldparteditor.text.DatParser.parseLine(line, n, 0, .5f, .5f, .5f, 1f, View.DUMMY_REFERENCE, View.ID, View.ACCURATE_ID, d, true, new java.util.HashSet<>());
            for (ParsingResult r : found)
                if (r.getMessage() != null) out.append(n).append('\t').append(r.getResultType()).append('\t').append(r.getType()).append('\t').append(r.getMessage()).append('\n');
        }
        return out.toString();
    }
    private static final Set<String> OWN_KEYS = Set.of("select", "hide", "points", "view", "handle", "result");

    /** The main window object without its widgets; the tools ask it for state but never draw. */
    static class Quiet extends Editor3DWindow {
        @Override public void updateTreeUnsavedEntries() { }
        @Override public void disableSelectionTab() { }
        @Override public void updateBgPictureTab() { }
        @Override public void refreshLockedPerspectiveButton(org.nschmidt.ldparteditor.composite.Composite3D lastSelectedComposite) { }
        @Override public void updateInitialScale(BigDecimal length, BigDecimal factor, boolean keepsLength) { }
        @Override public org.eclipse.swt.widgets.Shell getShell() { return null; }
        @Override public org.nschmidt.ldparteditor.composite.Composite3D getCurrentCoposite3d() { return view; }
    }

    /** The file these points belong to. */
    static DatFile file(VertexManager v) throws Exception {
        Field f = Class.forName("org.nschmidt.ldparteditor.data.VM00Base").getDeclaredField("linkedDatFile");
        f.setAccessible(true);
        return (DatFile) f.get(v);
    }

    private static float[] numbers(String text) {
        String[] words = text.trim().split("\\s+");
        float[] numbers = new float[words.length];
        for (int i = 0; i < numbers.length; i++) numbers[i] = Float.parseFloat(words[i]);
        return numbers;
    }

    private static void field(Object of, String name, Object value) throws Exception {
        Field f = org.nschmidt.ldparteditor.composite.Composite3D.class.getDeclaredField(name);
        unsafe().putObject(of, unsafe().objectFieldOffset(f), value);
    }

    private static sun.misc.Unsafe unsafe() throws Exception {
        Field f = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        return (sun.misc.Unsafe) f.get(null);
    }

    /** From where the part of this job is seen. */
    private static org.nschmidt.ldparteditor.composite.Composite3D view;
    /** An object that nobody has prepared. */
    static <T> T blank(Class<T> type) throws Exception {
        return type.cast(unsafe().allocateInstance(type));
    }

    private static void look(DatFile d, Map<String, String> keys) throws Exception {
        var c = blank(org.nschmidt.ldparteditor.composite.QuietView.class);
        float[] r = numbers(keys.getOrDefault("view", "1 0 0 0 1 0 0 0 1"));
        var turn = new org.lwjgl.util.vector.Matrix4f();
        turn.m00 = r[0]; turn.m10 = r[1]; turn.m20 = r[2];
        turn.m01 = r[3]; turn.m11 = r[4]; turn.m21 = r[5];
        turn.m02 = r[6]; turn.m12 = r[7]; turn.m22 = r[8];
        var generator = new org.lwjgl.util.vector.Vector4f[3];
        // The rows of a rotation are the directions of the screen: right, down and away.
        for (int i = 0; i < 3; i++) generator[i] = new org.lwjgl.util.vector.Vector4f(r[3 * i], r[3 * i + 1], r[3 * i + 2], 1f);
        field(c, "viewportRotation", turn);
        field(c, "viewportMatrix", turn);
        field(c, "viewportMatrixInv", org.lwjgl.util.vector.Matrix4f.invert(turn, null));
        field(c, "viewportTranslation", new org.lwjgl.util.vector.Matrix4f());
        field(c, "viewportGenerator", generator);
        field(c, "perspective", new PerspectiveCalculator(c));
        var handle = new org.nschmidt.ldparteditor.helper.Manipulator();
        if (keys.containsKey("handle")) {
            String[] w = keys.get("handle").trim().split("\\s+");
            handle.setAccuratePosition(new BigDecimal(w[0]), new BigDecimal(w[1]), new BigDecimal(w[2]));
            String[] axes = {"accurateXaxis", "accurateYaxis", "accurateZaxis"};
            for (int i = 0; i < 3; i++) {
                Field f = handle.getClass().getDeclaredField(axes[i]);
                f.setAccessible(true);
                f.set(handle, new BigDecimal[] {new BigDecimal(w[3 + 3 * i]), new BigDecimal(w[4 + 3 * i]), new BigDecimal(w[5 + 3 * i])});
            }
        }
        field(c, "manipulator", handle);
        field(c, "lockableDatFileReference", d);
        d.setLastSelectedComposite(c);
        view = c;
    }

    /** Names everything that can be selected: lines by their number, shapes in files also by their place there. */
    private static Map<GData, String> names(DatFile d) throws Exception {
        Map<GData, String> names = new HashMap<>();
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) {
            GData g = d.getDrawPerLineNoClone().getValue(n);
            if (g.type() > 0 && g.type() < 6) names.put(g, "line " + n);
            if (g.type() == 1) inside((GData1) g, "inside " + n + " ", names, new int[1]);
        }
        return names;
    }

    private static void inside(GData1 file, String start, Map<GData, String> names, int[] count) throws Exception {
        Field f = GData1.class.getDeclaredField("myGData");
        f.setAccessible(true);
        for (GData g = (GData) f.get(file); g != null; g = g.getNext()) {
            if (g.type() == 1) inside((GData1) g, start, names, count);
            boolean measures = g instanceof GData2 l && !l.isLine || g instanceof GData3 t && !t.isTriangle;
            if (g.type() > 1 && g.type() < 6 && !measures) names.put(g, start + count[0]);
            if (g.type() > 1 && g.type() < 6 && !measures || g.type() == 0 && g.toString().startsWith("0 !LPE VERTEX")) count[0]++;
        }
    }

    /** Every selected line, every selected shape of a file with its line and its place there, and all points. */
    private static String selection(DatFile d) throws Exception {
        VertexManager v = d.getVertexManager();
        java.util.TreeSet<String> out = new java.util.TreeSet<>();
        Map<GData, String> names = names(d);
        for (GData g : v.getSelectedData()) if (names.containsKey(g)) out.add(names.get(g));
        for (Vertex p : v.getSelectedVertices()) out.add("point " + p.xp.stripTrailingZeros().toPlainString() + " " + p.yp.stripTrailingZeros().toPlainString() + " " + p.zp.stripTrailingZeros().toPlainString());
        return String.join("\n", out) + "\n";
    }

    /** Every selected solid body. The original keeps them apart from everything else that is selected. */
    private static String bodies(DatFile d) {
        StringBuilder out = new StringBuilder();
        Set<GDataCSG> selected = GDataCSG.getSelection(d);
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++)
            if (d.getDrawPerLineNoClone().getValue(n) instanceof GDataCSG g && selected.contains(g)) out.append("line ").append(n).append('\n');
        return out.toString();
    }

    private static String handle(DatFile d) {
        var m = d.getLastSelectedComposite().getManipulator();
        BigDecimal[] p = m.getAccuratePosition(), x = m.getAccurateXaxis(), y = m.getAccurateYaxis(), z = m.getAccurateZaxis();
        BigDecimal[] all = {p[0], p[1], p[2], x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2]};
        return "1 0 " + java.util.Arrays.stream(all).map(BigDecimal::toPlainString).collect(java.util.stream.Collectors.joining(" ")) + " handle\n";
    }

    static <T> T fill(T settings, Map<String, String> keys) throws Exception {
        for (Map.Entry<String, String> e : keys.entrySet()) {
            if (OWN_KEYS.contains(e.getKey())) continue;
            Method setter = null;
            for (Method m : settings.getClass().getMethods())
                if (m.getName().equalsIgnoreCase("set" + e.getKey()) && m.getParameterCount() == 1) setter = m;
            if (setter == null) throw new IllegalArgumentException("no setting " + e.getKey());
            Class<?> t = setter.getParameterTypes()[0];
            String s = e.getValue();
            setter.invoke(settings, t == int.class ? (Object) Integer.valueOf(s) : t == boolean.class ? Boolean.valueOf(s)
                : t == double.class ? Double.valueOf(s) : t == BigDecimal.class ? new BigDecimal(s) : s);
        }
        return settings;
    }

    private static void start(String library) throws Exception {
        Field window = Editor3DWindow.class.getDeclaredField("window");
        window.setAccessible(true);
        window.set(null, blank(Quiet.class));
        Editor3DWindow.getAlive().set(true);
        UserSettingState s = new UserSettingState();
        s.setLdrawFolderPath(library);
        s.setUnofficialFolderPath(library + "/none");
        s.setAuthoringFolderPath(library + "/none");
        WorkbenchManager.setUserSettingState(s);
        Project.setProjectPath(library + "/none");
        LDConfig.loadConfig(library + "/LDConfig.ldr");
    }

    private static void select(DatFile d, Map<String, String> keys) throws Exception {
        VertexManager v = d.getVertexManager();
        String what = keys.getOrDefault("select", "all");
        if (keys.containsKey("hide")) hide(d, keys.get("hide"));
        Vertex last = null;
        for (String p : keys.getOrDefault("points", "").split(";")) {
            if (p.isBlank()) continue;
            String[] w = p.trim().split("\\s+");
            Vertex point = new Vertex(new BigDecimal(w[0]), new BigDecimal(w[1]), new BigDecimal(w[2]));
            if (!v.getVertices().contains(point)) throw new IllegalArgumentException("no point " + p);
            v.getSelectedVertices().add(point);
            last = point;
        }
        Field f = Class.forName("org.nschmidt.ldparteditor.data.VM00Base").getDeclaredField("lastSelectedVertex");
        f.setAccessible(true);
        f.set(v, last);
        if (what.equals("none")) return;
        if (what.equals("all")) { v.selectAll(new SelectorSettings(), true); return; }
        mark(d, what);
    }

    private static void mark(DatFile d, String what) throws Exception {
        VertexManager v = d.getVertexManager();
        for (String range : what.split(",")) {
            if (range.contains("#")) { markInside(d, "inside " + range.replace('#', ' ')); continue; }
            String[] ends = range.split("-");
            for (int n = Integer.parseInt(ends[0]); n <= Integer.parseInt(ends[ends.length - 1]); n++) v.addTextLineToSelection(n);
        }
    }

    private static void markInside(DatFile d, String name) throws Exception {
        VertexManager v = d.getVertexManager();
        for (var e : names(d).entrySet()) if (e.getValue().equals(name)) {
            v.getSelectedData().add(e.getKey());
            switch (e.getKey()) {
                case GData2 g -> v.getSelectedLines().add(g);
                case GData3 g -> v.getSelectedTriangles().add(g);
                case GData4 g -> v.getSelectedQuads().add(g);
                case GData5 g -> v.getSelectedCondlines().add(g);
                default -> { }
            }
        }
    }

    private static void hide(DatFile d, String what) throws Exception {
        VertexManager v = d.getVertexManager();
        mark(d, what);
        for (GData g : Set.copyOf(v.getSelectedData()))
            for (VertexInfo i : v.getLineLinkedToVertices().getOrDefault(g, Set.of())) v.getSelectedVertices().add(i.getVertex());
        v.hideSelection();
    }

    /** The tools run off the window thread while that thread keeps answering, as in the real program. */
    private static String runOffThread(Tool tool, VertexManager v, Map<String, String> keys) {
        Display display = Display.getDefault();
        String[] failure = {null};
        boolean[] done = {false};
        Thread t = new Thread(() -> {
            try { tool.run(v, keys); } catch (Throwable e) { failure[0] = e.toString(); e.printStackTrace(); }
            done[0] = true;
            display.wake();
        });
        t.start();
        while (!done[0]) if (!display.readAndDispatch()) display.sleep();
        while (display.readAndDispatch()) { }
        return failure[0];
    }

    public static void main(String[] args) throws Exception {
        start(args[0]);
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = in.readLine()) != null;) {
            if (line.isBlank()) continue;
            String[] job = line.split("\t");
            Map<String, String> keys = new HashMap<>();
            for (int i = 3; i < job.length; i++) keys.put(job[i].substring(0, job[i].indexOf('=')), job[i].substring(job[i].indexOf('=') + 1));
            Tool tool = TOOLS.get(job[2]);
            Report report = REPORTS.get(job[2]);
            if (tool == null && report == null) { System.out.println("failed\t0\tunknown tool " + job[2]); continue; }
            MessageBox.SHOWN.clear();
            DatFile d = new DatFile(job[0], "", false, DatType.PART);
            // Files with the same name share this.
            GDataCSG.getSelection(d).clear();
            d.parseForData(false);
            String failure = null;
            long t = System.nanoTime();
            String result = null;
            if (report != null) try { result = report.make(d); } catch (Exception e) { failure = e.toString(); e.printStackTrace(); }
            else try { look(d, keys); select(d, keys); failure = runOffThread(tool, d.getVertexManager(), keys); }
            catch (Exception e) { failure = e.toString(); }
            long ms = (System.nanoTime() - t) / 1_000_000;
            if ("selection".equals(keys.get("result"))) result = selection(d);
            if ("bodies".equals(keys.get("result"))) result = bodies(d);
            if ("handle".equals(keys.get("result"))) result = handle(d);
            d.getVertexManager().setModifiedNoSync();
            Path out = Path.of(job[1]);
            if (out.getParent() != null) Files.createDirectories(out.getParent());
            Files.writeString(out, result == null ? d.getText() : result);
            // Otherwise the next job on this file would start from this one's result.
            Project.getUnsavedFiles().clear();
            Project.getParsedFiles().clear();
            Project.getOpenedFiles().clear();
            System.out.println((failure == null ? "ok" : "failed") + "\t" + ms + "\t" + (failure == null ? String.join(" | ", MessageBox.SHOWN) : failure).replaceAll("\\s+", " "));
            System.out.flush();
        }
        System.exit(0);
    }
}
