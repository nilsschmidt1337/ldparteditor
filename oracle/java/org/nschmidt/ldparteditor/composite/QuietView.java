package org.nschmidt.ldparteditor.composite;
import org.eclipse.swt.graphics.Point;
import org.eclipse.swt.graphics.Rectangle;
/** A 3D view without its widget. The tools ask it from where the part is seen and where the manipulator is. */
public class QuietView extends Composite3D {
    private QuietView() { super(null); }
    @Override public Point getSize() { return new Point(1000, 1000); }
    @Override public Rectangle getBounds() { return new Rectangle(0, 0, 1000, 1000); }
    @Override public boolean isDisposed() { return true; }
}
