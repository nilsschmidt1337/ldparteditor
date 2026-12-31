package org.nschmidt.ldparteditor.composite;

import org.eclipse.swt.widgets.Composite;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.helper.composite3d.PerspectiveCalculator;
import org.nschmidt.ldparteditor.state.KeyStateManager;

/** A view that says what the pointer did, without a screen. It is here because only this package may make views. */
public class Pointed extends Composite3D {
    public KeyStateManager keys;
    public Vector4f start, width, height;
    public Matrix4f turn;
    public float zoom;
    public boolean through, controls;
    public PerspectiveCalculator released;

    Pointed() { super((Composite) null); }

    @Override public KeyStateManager getKeys() { return keys; }
    @Override public Vector4f getSelectionStart() { return start; }
    @Override public Vector4f getSelectionWidth() { return width; }
    @Override public Vector4f getSelectionHeight() { return height; }
    @Override public Matrix4f getRotation() { return turn; }
    @Override public float getZoomLevel() { return zoom; }
    @Override public boolean hasNegDeterminant() { return false; }
    @Override public boolean isWarpedSelection() { return false; }
    @Override public boolean isShowingHiddenVertices() { return through; }
    @Override public boolean isShowingCondlineControlPoints() { return controls; }
    @Override public PerspectiveCalculator getPerspectiveCalculator() { return released; }
}
