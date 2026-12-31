package org.nschmidt.ldparteditor.dialog.selectgdata;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import org.eclipse.jface.dialogs.IDialogConstants;
import org.eclipse.swt.widgets.Shell;
/** Chooses the last of the lines it is asked about, or the first one, so nothing waits for a person. */
public class SelectionDialog<T> {
    public static boolean choosesFirst;
    private final List<T> data = new ArrayList<>();
    public SelectionDialog(Shell parent, String title, String icon) { }
    public void addData(Collection<T> more) { data.addAll(more); }
    public T getSelection() { return data.get(choosesFirst ? 0 : data.size() - 1); }
    public int open() { return IDialogConstants.OK_ID; }
}
