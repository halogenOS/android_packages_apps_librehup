// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import android.media.session.MediaSession.Token;
import org.halogenos.librehup.projected.contract.TextFieldParcel;

interface IProjectedAppHost {
    const int MAX_PAGES = 8;

    oneway void setHandlesBack(int window, boolean handles);
    oneway void setPassthrough(int window, boolean passthrough);
    oneway void setCardSize(int window, float width, float height);
    oneway void openApp(String app);
    oneway void showLauncher();
    oneway void cardsChanged(in String[] names);
    oneway void openPage(int window, String page);
    oneway void requestClose(int window);
    oneway void setMediaSession(in @nullable Token session);
    oneway void setTextField(int window, in @nullable TextFieldParcel field);
}
