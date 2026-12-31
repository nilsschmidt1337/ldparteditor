import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Field;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.Shell;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.Task;
import org.nschmidt.ldparteditor.helper.compositetext.SubfileCompiler;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.state.KeyStateManager;
import org.nschmidt.ldparteditor.text.Stl2Dat;
import org.nschmidt.ldparteditor.text.UTF8BufferedReader;
import org.nschmidt.ldparteditor.widget.Tree;
import org.nschmidt.ldparteditor.widget.TreeItem;
import org.nschmidt.ldparteditor.workbench.*;

/**
 * What the original does with files. Each line of input is an operation, its files and settings; results are files:
 * {@code settings OUT}, {@code read IN OUT}, {@code save IN OUT}, {@code stl IN OUT}, {@code search PATTERN TEXTS OUT},
 * {@code extract IN LINES PIECE REST} and {@code spread IN PROJECT} (writes every file of a block into the project).
 */
public final class Files {
    public static void main(String[] args) {
        // The window toolkit keeps the program alive if this fails.
        try { run(args); } catch (Exception e) { e.printStackTrace(); System.exit(1); }
        System.exit(0);
    }

    private static void run(String[] args) throws Exception {
        List<String[]> jobs = new ArrayList<>();
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = in.readLine()) != null;) jobs.add(line.split("\t"));
        // Without a window the program writes what it knows; with one it asks the window.
        for (String[] job : jobs) if (job[0].equals("settings")) settings(job[1]);
        var start = Oracle.class.getDeclaredMethod("start", String.class);
        start.setAccessible(true);
        start.invoke(null, args[0]);
        addTree();
        for (String[] job : jobs) {
            switch (job[0]) {
                case "read" -> read(job[1], job[2]);
                case "save" -> save(job[1], job[2]);
                case "stl" -> write(job[2], Stl2Dat.convertStlToDatFile(job[1], author()));
                case "search" -> search(job[1], job[2], job[3]);
                case "extract" -> extract(job[1], job[2], job[3], job[4]);
                case "spread" -> spread(job[1], job[2]);
                default -> { }
            }
            System.out.println("ok\t" + String.join("\t", job));
        }
    }

    /** The window of {@link Oracle} with empty lists of files, which forgets none. */
    static final class Listing extends Oracle.Quiet {
        @Override public String getSearchCriteria() { return ""; }
        @Override public void search(String word) { }
        @Override public void cleanupClosedData() { }
    }

    private static void addTree() throws Exception {
        Field unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        unsafe.setAccessible(true);
        Object listing = ((sun.misc.Unsafe) unsafe.get(null)).allocateInstance(Listing.class);
        Field window = Editor3DWindow.class.getDeclaredField("window");
        window.setAccessible(true);
        window.set(null, listing);
        Tree tree = new Tree(new Shell(Display.getDefault()), 1, 1);
        for (String kind : new String[] {"Parts", "Subparts", "Primitives", "Primitives8", "Primitives48"}) {
            Field item = Class.forName("org.nschmidt.ldparteditor.shell.editor3d.Editor3DDesign").getDeclaredField("treeItemProject" + kind + "Ptr");
            item.setAccessible(true);
            TreeItem folder = new TreeItem(tree);
            folder.setData(new ArrayList<DatFile>());
            item.set(listing, new TreeItem[] {folder});
        }
    }

    private static void write(String path, String text) throws Exception {
        java.nio.file.Files.writeString(Path.of(path), text);
    }

    private static UserSettingState author() {
        UserSettingState state = new UserSettingState();
        state.setRealUserName("Ann Example");
        state.setLdrawUserName("annex");
        state.setLicense("0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt");
        return state;
    }

    private static void settings(String out) throws Exception {
        WorkbenchManager.createDefaultWorkbench();
        // Only this makes the state for a theme.
        WorkbenchManager.loadWorkbench(WorkbenchManager.SETTINGS_GZ);
        UserSettingState state = author();
        state.setIconSize(2);
        state.setAutosaveIntervalInMinutes(5);
        state.setViewportScaleFactor(1.5);
        state.setPartReview3dViewCount(2);
        state.getUserPalette().addAll(List.of(new GColour(4, 1f, 0f, 0f, 1f), new GColour(-1, 0.2f, 0.4f, 0.6f, 1f), new GColour(72, .5f, .5f, .5f, 1f)));
        KeyStateManager.changeKey("120+Ctrl+Shift", "Ctrl+Shift+X", Task.UNDO);
        WorkbenchManager.setUserSettingState(state);
        Theming.setCurrentTheme(Theming.DRACULA);
        if (!WorkbenchManager.saveWorkbench(out)) throw new IllegalStateException("not saved");
    }

    private static void read(String in, String out) throws Exception {
        StringBuilder lines = new StringBuilder();
        try (UTF8BufferedReader reader = new UTF8BufferedReader(in)) {
            for (String line; (line = reader.readLine()) != null;) lines.append(line).append('\n');
        }
        write(out, lines.toString());
    }

    private static DatFile open(String in) {
        DatFile file = new DatFile(in, "", false, DatType.PART);
        file.parseForData(false);
        return file;
    }

    private static void save(String in, String out) {
        DatFile file = new DatFile(in, "", false, DatType.PART);
        file.setText(java.util.Objects.requireNonNull(file.getText()));
        file.setNewName(out);
        file.saveForced();
    }

    private static void search(String pattern, String texts, String out) throws Exception {
        StringBuilder found = new StringBuilder();
        String[] patterns = java.nio.file.Files.readString(Path.of(pattern)).split("\n");
        List<String> all = java.nio.file.Files.readAllLines(Path.of(texts));
        for (String one : patterns) {
            // The original forgets the brackets, so that an alternative splits the whole expression.
            String criteria = ".*(?:" + one + ").*";
            try { "42".matches(criteria); } catch (Exception e) { found.append(one).append("\twrong\n"); continue; }
            // The original minds capitals, which only hides what people look for.
            Pattern compiled = Pattern.compile(criteria, Pattern.CASE_INSENSITIVE);
            List<String> hits = new ArrayList<>();
            for (int i = 0; i < all.size(); i++) if (compiled.matcher(all.get(i)).matches()) hits.add(Integer.toString(i));
            found.append(one).append('\t').append(String.join(" ", hits)).append('\n');
        }
        write(out, found.toString());
    }

    private static void extract(String in, String lines, String piece, String rest) throws Exception {
        Display.getDefault();
        DatFile file = open(in);
        VertexManager manager = file.getVertexManager();
        for (String line : lines.split(",")) manager.addTextLineToSelection(Integer.parseInt(line));
        manager.addSnapshot();
        manager.copy();
        manager.extendClipboardContent(true);
        StringBuilder text = new StringBuilder();
        for (GData data : VertexManager.getClipboard()) text.append(data).append('\n');
        write(piece, text.toString());
        manager.delete(false, true);
        manager.setModifiedNoSync();
        write(rest, file.getText());
    }

    private static void spread(String in, String project) throws Exception {
        Project.setProjectPath(project);
        DatFile file = open(in);
        file.setProjectFile(true);
        Project.setFileToEdit(file);
        SubfileCompiler.compile(file, false, true);
        for (DatFile made : new ArrayList<>(Project.getUnsavedFiles())) {
            if (made == file) continue;
            Path path = Path.of(made.getNewName());
            java.nio.file.Files.createDirectories(path.getParent());
            java.nio.file.Files.writeString(path, made.getText());
        }
    }
}
