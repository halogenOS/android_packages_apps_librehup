// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.AudioFormatParcel;
import org.halogenos.librehup.projected.contract.IRingFlow;

interface IAudioStream {
    const int HEADER_BYTES = 256;
    const int CAPACITY_OFFSET = 0;
    const int WRITE_POSITION_OFFSET = 64;
    const int MOVED_AT_OFFSET = 72;
    const int READ_POSITION_OFFSET = 128;
    const int STATE_OFFSET = 136;
    const int SEQUENCE_OFFSET = 192;
    const int GENERATION_OFFSET = 200;
    const int PLAYED_POSITION_OFFSET = 208;
    const int PLAYED_TIME_OFFSET = 216;
    const int ADVANCING_OFFSET = 224;
    const int UNDERRUNS_OFFSET = 232;

    oneway void play();
    oneway void pause();
    void changeFormat(long position, in AudioFormatParcel format);
    long flush();
    void end(long position);
    oneway void close();
    @nullable IRingFlow rings();
}
