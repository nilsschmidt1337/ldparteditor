import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.io.File;
import java.math.BigDecimal;
import java.text.DecimalFormat;
import java.text.DecimalFormatSymbols;
import java.util.Base64;
import java.util.Locale;
import java.util.Map;
import org.eclipse.swt.widgets.Shell;
import org.lwjgl.util.vector.Matrix4f;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.View;
import org.nschmidt.ldparteditor.helper.compositetext.DataMetacommandImporter;
import org.nschmidt.ldparteditor.helper.math.ThreadsafeHashMap;
import org.nschmidt.ldparteditor.helper.math.Vector3d;

/** What the views calculate before they draw. All of it is about the lines of the file itself; its files are left out. */
final class Views implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) { }

    @Override public void addReports(Map<String, Oracle.Report> reports) {
        reports.put("texture-places", Views::places);
        reports.put("texture-problems", Oracle::problems);
        reports.put("pictures", Views::pictures);
        reports.put("embed", Views::embed);
        reports.put("measures", Views::measures);
        reports.put("conditionals", Views::conditionals);
    }

    private interface Visit { void line(int number, GData line) throws Exception; }

    private static void each(DatFile d, Visit visit) throws Exception {
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) visit.line(n, d.getDrawPerLineNoClone().getValue(n));
    }

    private static Object get(Object of, Class<?> type, String name) throws Exception {
        Field f = type.getDeclaredField(name);
        f.setAccessible(true);
        return f.get(of);
    }

    private static Method method(Class<?> type, String name) {
        for (Method m : type.getDeclaredMethods()) if (m.getName().equals(name)) { m.setAccessible(true); return m; }
        throw new IllegalArgumentException(name);
    }

    /** The pictures that lines name, and for every surface after them the places of its corners in the picture. */
    private static String places(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        GTexture[] texture = {null};
        each(d, (n, g) -> {
            if (g instanceof GDataTEX t) {
                GTexture linked = (GTexture) get(t, GDataTEX.class, "linkedTexture");
                String meta = get(t, GDataTEX.class, "meta").toString();
                if (linked != null && (meta.equals("START") || meta.equals("NEXT"))) {
                    texture[0] = linked;
                    out.append(n).append("\tpicture\t").append(get(linked, GTexture.class, "texture")).append('\t').append(get(linked, GTexture.class, "glossmap")).append('\n');
                } else texture[0] = null;
            }
            if (texture[0] == null || g.type() != 3 && g.type() != 4) return;
            boolean isTriangle = g.type() == 3;
            for (int i = 1; i <= (isTriangle ? 3 : 4); i++) {
                Object[] at = {get(g, g.getClass(), "x" + i), get(g, g.getClass(), "y" + i), get(g, g.getClass(), "z" + i), View.DUMMY_REFERENCE, g};
                Method m = method(GTexture.class, "calcUVcoords" + i);
                m.invoke(texture[0], i == 1 ? at : java.util.Arrays.copyOf(at, 4));
            }
            float[] uv = (float[]) method(GTexture.class, "getUVcoords").invoke(texture[0], isTriangle, g);
            out.append(n).append("\tcorners");
            for (int i = 0; i < (isTriangle ? 6 : 8); i++) out.append('\t').append(uv[i]);
            out.append('\n');
        });
        return out.toString();
    }

    /** The files that {@code !DATA} lines hold, as they would be saved. */
    private static String pictures(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        each(d, (n, g) -> {
            if (g instanceof GDataBinary data) out.append(data.toString().substring(8)).append('\t').append(Base64.getEncoder().encodeToString(data.loadBinary())).append('\n');
        });
        return out.toString();
    }

    /** The lines that would put the file itself into a part. */
    private static String embed(DatFile d) throws Exception {
        Method m = DataMetacommandImporter.class.getDeclaredMethod("importPng", int.class, String.class, File.class, Shell.class);
        m.setAccessible(true);
        return ((String) m.invoke(null, 1, "<L1>", new File(d.getOldName()), null)).replace("<L1>", "").replace("<br>", "\n");
    }

    /** The numbers at distances and angles, with the constants, classes and the format that the views use. */
    private static String measures(DatFile d) throws Exception {
        DecimalFormat format = new DecimalFormat(View.NUMBER_FORMAT4F, new DecimalFormatSymbols(Locale.US));
        BigDecimal stud = (BigDecimal) get(null, GData2.class, "STUD_PER_LDU");
        StringBuilder out = new StringBuilder();
        each(d, (n, g) -> {
            boolean isDistance = g instanceof GData2 l && !l.isLine, isAngle = g instanceof GData3 t && !t.isTriangle;
            if (!isDistance && !isAngle) return;
            Vector3d[] p = new Vector3d[isAngle ? 3 : 2];
            for (int i = 0; i < p.length; i++) {
                BigDecimal[] at = new BigDecimal[3];
                for (int k = 0; k < 3; k++) at[k] = (BigDecimal) get(g, g.getClass(), "xyz".charAt(k) + "" + (i + 1) + "p");
                p[i] = new Vector3d(at[0], at[1], at[2]);
            }
            out.append(n);
            if (isAngle) {
                out.append('\t').append(format.format(new BigDecimal(Vector3d.angle(Vector3d.sub(p[0], p[1]), Vector3d.sub(p[0], p[2])))) + "°");
            } else {
                Vector3d way = Vector3d.sub(p[1], p[0]);
                BigDecimal length = way.length();
                for (BigDecimal value : new BigDecimal[] {length, length.multiply(GData2.MILLIMETRE_PER_LDU), length.multiply(stud), way.x, way.y, way.z})
                    out.append('\t').append(format.format(value));
            }
            out.append('\n');
        });
        return out.toString();
    }

    /** Which conditional lines are seen from directions that turn by 30 and tilt by 25 degrees. */
    private static String conditionals(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        for (int turn = 0; turn < 12; turn++) for (int tilt = -3; tilt <= 3; tilt++) {
            Matrix4f view = new Matrix4f();
            Matrix4f.rotate((float) Math.toRadians(25 * tilt), new org.lwjgl.util.vector.Vector3f(1f, 0f, 0f), view, view);
            Matrix4f.rotate((float) Math.toRadians(30 * turn), new org.lwjgl.util.vector.Vector3f(0f, 1f, 0f), view, view);
            out.append(view.m00 + " " + view.m10 + " " + view.m20 + " " + view.m01 + " " + view.m11 + " " + view.m21);
            each(d, (n, g) -> {
                if (g.type() != 5) return;
                Field shown = GData5.class.getDeclaredField("wasShown");
                shown.setAccessible(true);
                shown.setBoolean(g, false);
                method(GData5.class, "isShown").invoke(g, view, new ThreadsafeHashMap<GData1, Matrix4f>(), 1f);
                out.append('\t').append(shown.getBoolean(g) ? n : -n);
            });
            out.append('\n');
        }
        return out.toString();
    }
}
