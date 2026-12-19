// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal data class CarLocation(val latitude: Double, val longitude: Double) {
    companion object : TemplatedProtocolClass<CarLocation>("androidx.car.app.model.CarLocation") {
        override fun TemplatedFields.read() =
            CarLocation(latitude = double("mLat", absent = 0.0), longitude = double("mLng", absent = 0.0))
    }
}

internal data class PlaceMarker(val icon: CarIcon?, val label: CarText?, val color: CarColor?) {
    companion object : TemplatedProtocolClass<PlaceMarker>("androidx.car.app.model.PlaceMarker") {
        override fun TemplatedFields.read() =
            PlaceMarker(icon = obj("mIcon", CarIcon), label = obj("mLabel", CarText), color = obj("mColor", CarColor))
    }
}

internal data class Place(val location: CarLocation?, val marker: PlaceMarker?) {
    companion object : TemplatedProtocolClass<Place>("androidx.car.app.model.Place") {
        override fun TemplatedFields.read() =
            Place(location = obj("mLocation", CarLocation), marker = obj("mMarker", PlaceMarker))
    }
}

private data class RowMetadata(val place: Place?) {
    companion object : TemplatedProtocolClass<RowMetadata>("androidx.car.app.model.Metadata") {
        override fun TemplatedFields.read() = RowMetadata(obj("mPlace", Place))
    }
}

internal data class TemplatedToggle(
    val onCheckedChangeDelegate: OnCheckedChangeDelegate,
    val isChecked: Boolean,
    val isEnabled: Boolean,
) {
    companion object : TemplatedProtocolClass<TemplatedToggle>("androidx.car.app.model.Toggle") {
        override fun TemplatedFields.read() =
            TemplatedToggle(
                onCheckedChangeDelegate = required("mOnCheckedChangeDelegate", OnCheckedChangeDelegate),
                isChecked = boolean("mIsChecked", absent = false),
                isEnabled = boolean("mIsEnabled", absent = true),
            )
    }
}

internal sealed interface Item {
    companion object : TemplatedProtocolDecoder<Item> by TemplatedProtocolUnion<Item>(
        "an item",
        Row,
        GridItem,
        Chip,
        protocolClass("androidx.car.app.messaging.model.ConversationItem") { ConversationItem },
    )
}

internal data class Row(
    val isEnabled: Boolean,
    val title: CarText?,
    val texts: List<CarText>,
    val image: CarIcon?,
    val endImage: CarIcon?,
    val actions: List<Action>,
    val numericDecoration: Int,
    val toggle: TemplatedToggle?,
    val onClickDelegate: OnClickDelegate?,
    val place: Place?,
    val isBrowsable: Boolean,
    val rowImageType: Int,
    val rowEndImageType: Int,
) : Item {
    companion object : TemplatedProtocolClass<Row>("androidx.car.app.model.Row") {
        private const val NO_DECORATION = -1
        private const val SMALL_IMAGE = 1

        override fun TemplatedFields.read() =
            Row(
                isEnabled = boolean("mIsEnabled", absent = true),
                title = obj("mTitle", CarText),
                texts = list("mTexts", CarText),
                image = obj("mImage", CarIcon),
                endImage = obj("mEndImage", CarIcon),
                actions = list("mActions", Action),
                numericDecoration = int("mNumericDecoration", absent = NO_DECORATION),
                toggle = obj("mToggle", TemplatedToggle),
                onClickDelegate = obj("mOnClickDelegate", OnClickDelegate),
                place = obj("mMetadata", RowMetadata)?.place,
                isBrowsable = boolean("mIsBrowsable", absent = false),
                rowImageType = int("mRowImageType", absent = SMALL_IMAGE),
                rowEndImageType = int("mRowEndImageType", absent = SMALL_IMAGE),
            )
    }
}

internal data class GridItem(
    val isLoading: Boolean,
    val title: CarText?,
    val text: CarText?,
    val image: CarIcon?,
    val imageType: Int,
    val onClickDelegate: OnClickDelegate?,
) : Item {
    companion object : TemplatedProtocolClass<GridItem>("androidx.car.app.model.GridItem") {
        private const val LARGE_IMAGE = 2

        override fun TemplatedFields.read() =
            GridItem(
                isLoading = boolean("mIsLoading", absent = false),
                title = obj("mTitle", CarText),
                text = obj("mText", CarText),
                image = obj("mImage", CarIcon),
                imageType = int("mImageType", absent = LARGE_IMAGE),
                onClickDelegate = obj("mOnClickDelegate", OnClickDelegate),
            )
    }
}

internal data class Chip(
    val title: CarText?,
    val startIcon: CarIcon?,
    val endIcon: CarIcon?,
    val isSelected: Boolean,
    val onClickDelegate: OnClickDelegate?,
) : Item {
    companion object : TemplatedProtocolClass<Chip>("androidx.car.app.model.Chip") {
        override fun TemplatedFields.read() =
            Chip(
                title = obj("mTitle", CarText),
                startIcon = obj("mStartIcon", CarIcon),
                endIcon = obj("mEndIcon", CarIcon),
                isSelected = boolean("mIsSelected", absent = false),
                onClickDelegate = obj("mOnClickDelegate", OnClickDelegate),
            )
    }
}

internal data object ConversationItem : Item

internal data class ItemList(
    val selectedIndex: Int,
    val items: List<Item>,
    val onSelectedDelegate: OnSelectedDelegate?,
    val noItemsMessage: CarText?,
) {
    companion object : TemplatedProtocolClass<ItemList>("androidx.car.app.model.ItemList") {
        override fun TemplatedFields.read() =
            ItemList(
                selectedIndex = int("mSelectedIndex", absent = 0),
                items = list("mItems", Item),
                onSelectedDelegate = obj("mOnSelectedDelegate", OnSelectedDelegate),
                noItemsMessage = obj("mNoItemsMessage", CarText),
            )
    }
}

internal data class SectionedItemList(val itemList: ItemList, val header: CarText?) {
    companion object : TemplatedProtocolClass<SectionedItemList>("androidx.car.app.model.SectionedItemList") {
        override fun TemplatedFields.read() =
            SectionedItemList(itemList = required("mItemList", ItemList), header = obj("mHeader", CarText))
    }
}

internal data class Pane(val rows: List<Row>, val actions: List<Action>, val isLoading: Boolean, val image: CarIcon?) {
    companion object : TemplatedProtocolClass<Pane>("androidx.car.app.model.Pane") {
        override fun TemplatedFields.read() =
            Pane(
                rows = list("mRows", Row),
                actions = list("mActionList", Action),
                isLoading = boolean("mIsLoading", absent = false),
                image = obj("mImage", CarIcon),
            )
    }
}

internal class SectionFields(val itemsDelegate: RemoteItemList, val title: CarText?, val noItemsMessage: CarText?)

private const val SECTION_CLASS = "androidx.car.app.model.Section"
private const val SMALL_GRID_ITEMS = 1
private const val UNSET_IMAGE_SHAPE = 1

private fun TemplatedFields.sectionFields() =
    declaredBy(SECTION_CLASS) {
        SectionFields(
            itemsDelegate = obj("mItemsDelegate", RemoteItemList) ?: RemoteItemList.Empty,
            title = obj("mTitle", CarText),
            noItemsMessage = obj("mNoItemsMessage", CarText),
        )
    }

internal sealed class Section(fields: SectionFields) {
    val itemsDelegate = fields.itemsDelegate
    val title = fields.title
    val noItemsMessage = fields.noItemsMessage

    class Rows(fields: SectionFields, val initialSelectedIndex: Int) : Section(fields) {
        val isSelectionGroup get() = initialSelectedIndex >= 0
    }

    class Grid(fields: SectionFields, val itemSize: Int, val itemImageShape: Int) : Section(fields)

    class Chips(fields: SectionFields) : Section(fields)

    companion object : TemplatedProtocolDecoder<Section> by TemplatedProtocolUnion<Section>(
        "a section",
        protocolClass("androidx.car.app.model.RowSection") {
            Rows(sectionFields(), initialSelectedIndex = int("mInitialSelectedIndex", absent = -1))
        },
        protocolClass("androidx.car.app.model.GridSection") {
            Grid(
                sectionFields(),
                itemSize = int("mItemSize", absent = SMALL_GRID_ITEMS),
                itemImageShape = int("mItemImageShape", absent = UNSET_IMAGE_SHAPE),
            )
        },
        protocolClass("androidx.car.app.model.ChipSection") { Chips(sectionFields()) },
    )
}

internal data class Tab(val title: CarText?, val icon: CarIcon?, val contentId: String) {
    companion object : TemplatedProtocolClass<Tab>("androidx.car.app.model.Tab") {
        private const val EMPTY_CONTENT_ID = "EMPTY_TAB_CONTENT_ID"

        override fun TemplatedFields.read() =
            Tab(
                title = obj("mTitle", CarText),
                icon = obj("mIcon", CarIcon),
                contentId = string("mContentId") ?: EMPTY_CONTENT_ID,
            )
    }
}
