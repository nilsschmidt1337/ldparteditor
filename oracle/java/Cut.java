import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.dialog.selectgdata.SelectionDialog;
import org.nschmidt.ldparteditor.helper.composite3d.*;

/**
 * Tools that cut and find where things meet. Two more keys count for all of them: {@code hidden} hides lines before the
 * tool runs, given like {@code select}, and {@code result=shown} leaves only the lines that are shown afterwards.
 */
public final class Cut implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        add(tools, "isecalc", (v, k) -> v.isecalc(Oracle.fill(new IsecalcSettings(), k)));
        add(tools, "intersector", (v, k) -> v.intersector(Oracle.fill(new IntersectorSettings(), k), false));
        add(tools, "slicerpro", (v, k) -> v.slicerpro(Oracle.fill(new SlicerProSettings(), k)));
        add(tools, "lines2pattern", (v, k) -> v.lines2pattern());
        add(tools, "symsplitter", (v, k) -> v.symSplitter(Oracle.fill(new SymSplitterSettings(), k)));
        add(tools, "linecrossing", (v, k) -> {
            SelectionDialog.choosesFirst = "first".equals(k.get("reference"));
            v.intersectionVerticesBetweenLines3D(false);
        });
        add(tools, "linepiercing", (v, k) -> v.intersectionVerticesBetweenLinesAndSurfaces3D(false));
        add(tools, "overlaps", (v, k) -> v.findOverlaps(Oracle.fill(new OverlapSettings(), k)));
    }

    private static void add(Map<String, Oracle.Tool> tools, String name, Oracle.Tool tool) {
        tools.put(name, (v, given) -> {
            var keys = new HashMap<>(given);
            String hidden = keys.remove("hidden");
            var lines = Oracle.file(v).getDrawPerLineNoClone();
            var hide = GData.class.getDeclaredMethod("hide");
            hide.setAccessible(true);
            if (hidden != null) for (String range : hidden.split(",")) {
                String[] ends = range.split("-");
                for (int n = Integer.parseInt(ends[0]); n <= Integer.parseInt(ends[ends.length - 1]); n++) {
                    GData g = lines.getValue(n);
                    if (g.type() < 1 || g.type() > 5) continue;
                    hide.invoke(g);
                    hiddenData(v).add(g);
                }
            }
            tool.run(v, keys);
            if ("shown".equals(keys.get("result"))) removeHidden(v);
        });
    }

    @SuppressWarnings("unchecked")
    private static Set<GData> hiddenData(VertexManager v) throws Exception {
        Field f = Class.forName("org.nschmidt.ldparteditor.data.VM00Base").getDeclaredField("hiddenData");
        f.setAccessible(true);
        return (Set<GData>) f.get(v);
    }

    private static void removeHidden(VertexManager v) throws Exception {
        v.clearSelection();
        var lines = Oracle.file(v).getDrawPerLineNoClone();
        for (GData g : Set.copyOf(hiddenData(v))) {
            if (lines.getKey(g) == null) continue;
            switch (g) {
                case GData1 d -> v.getSelectedSubfiles().add(d);
                case GData2 d -> v.getSelectedLines().add(d);
                case GData3 d -> v.getSelectedTriangles().add(d);
                case GData4 d -> v.getSelectedQuads().add(d);
                case GData5 d -> v.getSelectedCondlines().add(d);
                default -> { continue; }
            }
            v.getSelectedData().add(g);
        }
        v.delete(false, false);
    }
}
