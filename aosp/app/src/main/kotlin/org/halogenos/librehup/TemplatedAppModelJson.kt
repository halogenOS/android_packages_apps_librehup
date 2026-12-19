// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal sealed interface IconImage {
    data class Standard(val spelling: StandardIconSpelling) : IconImage

    data class Picture(val key: ImageKey) : IconImage
}

internal interface TemplatedAppModelJson {
    val json: TemplatedAppJsonContext

    fun text(text: CarText?): String? = text.renderedWith(json.texts)

    fun requiredText(text: CarText?, what: String): String =
        requireNotNull(text(text)) { "The templated app sent $what without its text" }

    fun imageOf(icon: CarIcon): IconImage? =
        when (icon.type) {
            CarIcon.CUSTOM_TYPE -> icon.icon?.let(json.images::keyOf)?.let(IconImage::Picture)
            else -> spellingOf<StandardIconSpelling, Int>(icon.type)?.let(IconImage::Standard)
        }

    fun WireJsonObject.icon(name: String, icon: CarIcon?) {
        val image = icon?.let(::imageOf) ?: return
        icon(name, image, icon.tint)
    }

    fun WireJsonObject.icon(name: String, image: IconImage, tint: CarColor?) =
        obj(name) {
            obj("image") {
                when (image) {
                    is IconImage.Standard -> field("standard", image.spelling.wire)
                    is IconImage.Picture -> field("picture", image.key.value)
                }
            }
            color("tint", tint)
        }

    fun WireJsonObject.color(name: String, color: CarColor?) =
        when (color) {
            null -> Unit
            is CarColor.Custom -> obj(name) {
                obj("custom") {
                    field("light", color.light.toUInt().toLong())
                    field("dark", color.dark.toUInt().toLong())
                }
            }
            is CarColor.Standard -> field(name, spellingOf<StandardColorSpelling, Int>(color.type)?.wire)
        }

    fun WireJsonValue.action(action: Action, tap: Tap?) {
        val kind = requiredSpellingOf<ActionKindSpelling, Int>(action.type)
        val id = json.ids.take()
        tap?.let { json.targets.taps[id] = it }
        obj {
            field("id", id.value)
            field("kind", kind.wire)
            field("title", text(action.title))
            icon("icon", action.icon)
            color("background", action.backgroundColor)
            field("enabled", action.isEnabled)
            obj("flags") {
                field("primary", ActionFlag.Primary in action)
                field("persistent", ActionFlag.Persistent in action)
                field("default", ActionFlag.Default in action)
            }
        }
    }

    fun clickOf(action: Action): Tap? =
        action.onClickDelegate?.let { delegate -> Tap { delegate.sendClick(json.done) } }

    fun WireJsonObject.action(name: String, action: Action?) {
        if (action == null || spellingOf<ActionKindSpelling, Int>(action.type) == null) return
        field(name) { action(action, clickOf(action)) }
    }

    fun WireJsonObject.actions(name: String, actions: List<Action>?) =
        array(name, actions.orEmpty().filter { spellingOf<ActionKindSpelling, Int>(it.type) != null }) {
            action(it, clickOf(it))
        }

    fun WireJsonObject.actionStrip(name: String, strip: ActionStrip?) {
        strip ?: return
        obj(name) { actions("actions", strip.actions) }
    }

    fun WireJsonObject.header(name: String, header: Header?) = obj(name) { headerFields(header) }

    fun WireJsonObject.optionalHeader(name: String, header: Header?) {
        header ?: return
        header(name, header)
    }

    fun WireJsonObject.headerFields(header: Header?) {
        field("title", text(header?.title))
        action("start", header?.startHeaderAction)
        actions("end", header?.endHeaderActions)
    }

    fun WireJsonObject.titleHeader(name: String, title: CarText?, start: Action?) =
        obj(name) {
            field("title", text(title))
            action("start", start)
            actions("end", emptyList())
        }

    fun WireJsonObject.headerOrTitle(name: String, header: Header?, title: CarText?, start: Action?) =
        if (header != null) header(name, header) else titleHeader(name, title, start)

    fun WireJsonValue.row(row: Row, select: Tap?) {
        val id = json.ids.take()
        val tap = select ?: row.onClickDelegate?.let { delegate -> Tap { delegate.sendClick(json.done) } }
        tap?.let { json.targets.taps[id] = it }
        obj {
            field("id", id.value)
            field("title", requiredText(row.title, "a row"))
            array("texts", row.texts.mapNotNull(::text)) { string(it) }
            rowImage("image", row.image, row.rowImageType)
            rowImage("end_image", row.endImage, row.rowEndImageType)
            actions("actions", row.actions)
            field("numeric_decoration", row.numericDecoration.takeIf { it >= 0 })
            row.toggle?.let { toggle ->
                val delegate = toggle.onCheckedChangeDelegate
                json.targets.toggles[id] = Toggle { checked -> delegate.sendCheckedChange(checked, json.done) }
                obj("toggle") {
                    field("checked", toggle.isChecked)
                    field("enabled", toggle.isEnabled)
                }
            }
            field(
                "tap",
                when {
                    row.isBrowsable -> "browses"
                    tap != null -> "opens"
                    else -> "none"
                },
            )
            field("enabled", row.isEnabled)
            place("place", row.place)
        }
    }

    fun WireJsonObject.rowImage(name: String, icon: CarIcon?, type: Int) {
        val size = spellingOf<RowImageSizeSpelling, Int>(type) ?: return
        val image = icon?.let(::imageOf) ?: return
        obj(name) {
            icon("icon", image, icon.tint)
            field("size", size.wire)
        }
    }

    fun WireJsonObject.place(name: String, place: Place?) {
        val location = place?.location?.takeIf { it.latitude.isFinite() && it.longitude.isFinite() } ?: return
        obj(name) {
            field("latitude", location.latitude)
            field("longitude", location.longitude)
            place.marker?.let { marker ->
                obj("marker") {
                    field("label", text(marker.label))
                    color("color", marker.color)
                    icon("icon", marker.icon)
                }
            }
        }
    }

    fun WireJsonValue.rows(list: ItemList) = obj { rowsFields(list) }

    fun WireJsonObject.rowsFields(list: ItemList) {
        val selection = list.onSelectedDelegate
        val rows = list.items.filterIsInstance<Row>()
        array("items", rows.withIndex()) { (index, row) ->
            row(row, selection?.let { delegate -> Tap { delegate.sendSelected(index, json.done) } })
        }
        field("selected", list.selectedIndex.takeIf { selection != null && it in rows.indices })
        field("no_items_message", text(list.noItemsMessage))
    }

    fun WireJsonValue.gridItem(item: GridItem) {
        val id = json.ids.take()
        val click = item.onClickDelegate
        click?.let { delegate -> json.targets.taps[id] = Tap { delegate.sendClick(json.done) } }
        obj {
            field("id", id.value)
            field("title", text(item.title))
            field("text", text(item.text))
            val size = spellingOf<GridImageSizeSpelling, Int>(item.imageType)
            val icon = item.image
            val image = icon?.let(::imageOf)
            if (size != null && image != null) {
                obj("image") {
                    icon("icon", image, icon.tint)
                    field("size", size.wire)
                }
            }
            field("loading", item.isLoading)
            field("tappable", click != null)
        }
    }

    fun WireJsonValue.gridItems(items: List<GridItem>, noItemsMessage: CarText?) =
        obj {
            array("items", items) { gridItem(it) }
            field("no_items_message", text(noItemsMessage))
        }

    fun WireJsonValue.chip(chip: Chip) {
        val id = json.ids.take()
        chip.onClickDelegate?.let { delegate -> json.targets.taps[id] = Tap { delegate.sendClick(json.done) } }
        obj {
            field("id", id.value)
            field("title", requiredText(chip.title, "a chip"))
            icon("start_icon", chip.startIcon)
            icon("end_icon", chip.endIcon)
            field("selected", chip.isSelected)
        }
    }

    fun WireJsonValue.section(section: Section) {
        val items = json.sectionItems.of(section)
        obj {
            field("title", text(section.title))
            field("no_items_message", text(section.noItemsMessage))
            obj("items") {
                when (section) {
                    is Section.Rows -> obj("rows") {
                        val rows = items.filterIsInstance<Row>()
                        array("items", rows) { row(it, null) }
                        field(
                            "selected",
                            section.initialSelectedIndex.takeIf { section.isSelectionGroup && it in rows.indices },
                        )
                    }
                    is Section.Grid -> obj("grid") {
                        field("items") { gridItems(items.filterIsInstance<GridItem>(), noItemsMessage = null) }
                        field("item_size", requiredSpellingOf<GridSectionItemSizeSpelling, Int>(section.itemSize).wire)
                        field("image_shape", requiredSpellingOf<ImageShapeSpelling, Int>(section.itemImageShape).wire)
                    }
                    is Section.Chips -> array("chips", items.filterIsInstance<Chip>()) { chip(it) }
                }
            }
        }
    }

    fun WireJsonValue.pane(pane: Pane) =
        obj {
            array("rows", pane.rows) { row(it, null) }
            icon("image", pane.image)
            actions("actions", pane.actions)
        }
}
