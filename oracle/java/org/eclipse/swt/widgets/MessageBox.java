package org.eclipse.swt.widgets;
import java.util.ArrayList;
import java.util.List;
import org.eclipse.swt.SWT;
/** Notes the message a tool would have shown and answers OK, so nothing waits for a person. */
public class MessageBox {
    public static final List<String> SHOWN = new ArrayList<>();
    private String text = "";
    public MessageBox(Shell parent) { }
    public MessageBox(Shell parent, int style) { }
    public void setText(String s) { text = s; }
    public String getText() { return text; }
    public void setMessage(String s) { SHOWN.add(s); }
    public String getMessage() { return SHOWN.isEmpty() ? "" : SHOWN.get(SHOWN.size() - 1); }
    public int open() { return SWT.OK; }
}
