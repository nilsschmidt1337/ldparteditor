package org.eclipse.swt.dnd;
import org.eclipse.swt.widgets.Display;
/** Forgets what it gets, so that a comparison doesn't touch the clipboard of whoever starts it. */
public class Clipboard {
    public Clipboard(Display display) { }
    public void setContents(Object[] data, Transfer[] kinds) { }
    public Object getContents(Transfer kind) { return null; }
    public void clearContents() { }
    public void dispose() { }
}
