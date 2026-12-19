// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.util.Log

internal inline fun <reified T : Any> T.warn(message: String, failure: Throwable? = null) {
    Log.w(T::class.java.simpleName, message, failure)
}

internal inline fun <reified T : Any> T.info(message: String) {
    Log.i(T::class.java.simpleName, message)
}
