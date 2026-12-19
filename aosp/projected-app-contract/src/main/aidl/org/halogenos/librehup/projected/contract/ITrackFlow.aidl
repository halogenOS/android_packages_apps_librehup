// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.ITrackCollector;

interface ITrackFlow {
    oneway void collect(ITrackCollector collector);
}
