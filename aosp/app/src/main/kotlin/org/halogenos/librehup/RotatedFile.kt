// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import java.io.File

internal class RotatedFile(directory: File, name: String) {
    val current = File(directory, name)
    val oldestFirst = run {
        val digits = COPIES.toString().length
        (COPIES downTo 1).map { File(directory, "$name.${it.toString().padStart(digits, '0')}") } + current
    }

    companion object {
        const val MAXIMUM_KIBIBYTES = 4096
        const val COPIES = 7
    }
}
