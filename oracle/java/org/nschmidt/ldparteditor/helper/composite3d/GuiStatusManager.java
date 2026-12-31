package org.nschmidt.ldparteditor.helper.composite3d;

import org.nschmidt.ldparteditor.composite.Composite3D;
import org.nschmidt.ldparteditor.data.*;

/** Instead of the original's: there is no window with a line that tells what a view shows. */
public enum GuiStatusManager {
    INSTANCE;
    public static void updateStatus() { }
    public static void updateStatus(Composite3D view) { }
    public static void updateStatus(DatFile file) { }
    public static void updateSelection(StringBuilder line, VertexManager points) { }
}
