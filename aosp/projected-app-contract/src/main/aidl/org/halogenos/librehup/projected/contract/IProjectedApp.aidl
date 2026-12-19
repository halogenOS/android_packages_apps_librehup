// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import org.halogenos.librehup.projected.contract.AudioCapabilitiesParcel;
import org.halogenos.librehup.projected.contract.AudioFocusCode;
import org.halogenos.librehup.projected.contract.IAudioChannel;
import org.halogenos.librehup.projected.contract.IProjectedAppHost;
import org.halogenos.librehup.projected.contract.ITrackFlow;
import org.halogenos.librehup.projected.contract.MediaActionCode;
import org.halogenos.librehup.projected.contract.TextEditParcel;
import org.halogenos.librehup.projected.contract.WindowRoleCode;
import org.halogenos.librehup.projected.contract.WindowValuesParcel;

interface IProjectedApp {
    const String ACTION = "org.halogenos.librehup.PROJECTED_APP";
    const String MANIFEST = "org.halogenos.librehup.MANIFEST";
    const String PERMISSION = "org.halogenos.librehup.permission.BIND_PROJECTED_APP";
    const String LIBREHUP = "org.halogenos.librehup";
    const int VERSION = 1;

    int version();
    oneway void attach(IProjectedAppHost host);
    oneway void openWindow(int window, WindowRoleCode role, @nullable String name, in Surface surface,
        in WindowValuesParcel values);
    oneway void resizeWindow(int window, in Surface surface, in WindowValuesParcel values);
    oneway void updateWindow(int window, in WindowValuesParcel values);
    oneway void showWindow(int window);
    oneway void stopWindow(int window);
    oneway void closeWindow(int window);
    oneway void touch(int window, in MotionEvent event);
    oneway void key(int window, in KeyEvent event);
    boolean back(int window);
    oneway void offerAudio(IAudioChannel channel, in AudioCapabilitiesParcel capabilities);
    oneway void withdrawAudio();
    oneway void setAudioFocus(AudioFocusCode focus);
    oneway void openNowPlaying(int window);
    oneway void focusWindow(int window, boolean focused);
    oneway void editText(int window, long session, in TextEditParcel edit);
    oneway void controlMedia(MediaActionCode action);
    @nullable ITrackFlow currentTrack();
}
