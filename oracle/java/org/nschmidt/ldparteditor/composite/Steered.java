package org.nschmidt.ldparteditor.composite;

import org.eclipse.swt.graphics.Point;
import org.eclipse.swt.graphics.Rectangle;
import org.eclipse.swt.widgets.Composite;
import org.lwjgl.opengl.swt.GLCanvas;
import org.nschmidt.ldparteditor.opengl.OpenGLRenderer;

/** A 3D view without its widget that a mouse can work in. It is here because only this package may make views. */
public class Steered extends Composite3D {
    public Point size;
    public Frame frame;
    public Picture picture;
    public OpenGLRenderer renderer;

    private Steered() { super((Composite) null); }

    /** What lies around it. */
    public static class Frame extends ScalableComposite {
        private Frame() { super(null, 0); }
        @Override public Composite3D getComposite3D() { return null; }
        @Override public CompositeContainer getCompositeContainer() { return null; }
        @Override public org.eclipse.swt.custom.SashForm getSashForm() { return null; }
    }

    /** What it is drawn on. */
    public static class Picture extends GLCanvas {
        private Picture() { super(null, 0, null); }
        @Override public boolean forceFocus() { return true; }
    }

    @Override public Point getSize() { return size; }
    @Override public Rectangle getBounds() { return new Rectangle(0, 0, size.x, size.y); }
    @Override public Rectangle getScaledBounds() { return getBounds(); }
    @Override public boolean isDisposed() { return false; }
    @Override public Composite getParent() { return frame; }
    @Override public GLCanvas getCanvas() { return picture; }
    @Override public OpenGLRenderer getRenderer() { return renderer; }
}
