// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.net.Uri

internal sealed interface Template {
    companion object : TemplatedProtocolDecoder<Template> by TemplatedProtocolUnion<Template>(
        "a template",
        ListTemplate,
        GridTemplate,
        PaneTemplate,
        MessageTemplate,
        LongMessageTemplate,
        SearchTemplate,
        SignInTemplate,
        TabTemplate,
        PlaceListMapTemplate,
        SectionedItemTemplate,
        MediaPlaybackTemplate,
        InCallTemplate,
        TelephoneKeypadTemplate,
        NavigationTemplate,
        MapWithContentTemplate,
        MapTemplate,
        PlaceListNavigationTemplate,
        RoutePreviewNavigationTemplate,
    )
}

internal sealed interface MapContentTemplate : Template {
    companion object : TemplatedProtocolDecoder<MapContentTemplate> by TemplatedProtocolUnion<MapContentTemplate>(
        "a template beside a map",
        ListTemplate,
        GridTemplate,
        PaneTemplate,
        MessageTemplate,
        SectionedItemTemplate,
        MapTemplate,
        PlaceListNavigationTemplate,
        RoutePreviewNavigationTemplate,
    )
}

internal data class TemplateWrapper(val template: Template, val id: String, val screenStackDepth: Int) {
    companion object : TemplatedProtocolClass<TemplateWrapper>("androidx.car.app.model.TemplateWrapper") {
        override fun TemplatedFields.read() =
            TemplateWrapper(
                template = required("mTemplate", Template),
                id = string("mId").orEmpty(),
                screenStackDepth = count("mTemplateInfoForScreenStack"),
            )
    }
}

internal data class ListTemplate(
    val isLoading: Boolean,
    val header: Header?,
    val singleList: ItemList?,
    val sectionedLists: List<SectionedItemList>,
    val actionStrip: ActionStrip?,
    val actions: List<Action>,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<ListTemplate>("androidx.car.app.model.ListTemplate") {
        override fun TemplatedFields.read(): ListTemplate {
            val strip = obj("mActionStrip", ActionStrip)
            return ListTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                header = Header.of(obj("mHeader", Header), obj("mTitle", CarText), obj("mHeaderAction", Action), strip),
                singleList = obj("mSingleList", ItemList),
                sectionedLists = list("mSectionedLists", SectionedItemList),
                actionStrip = strip,
                actions = list("mActions", Action),
            )
        }
    }
}

internal data class GridTemplate(
    val isLoading: Boolean,
    val header: Header?,
    val singleList: ItemList?,
    val actionStrip: ActionStrip?,
    val actions: List<Action>,
    val itemSize: Int,
    val itemImageShape: Int,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<GridTemplate>("androidx.car.app.model.GridTemplate") {
        private const val SMALL_ITEMS = 1
        private const val UNSET_IMAGE_SHAPE = 1

        override fun TemplatedFields.read(): GridTemplate {
            val strip = obj("mActionStrip", ActionStrip)
            return GridTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                header = Header.of(obj("mHeader", Header), obj("mTitle", CarText), obj("mHeaderAction", Action), strip),
                singleList = obj("mSingleList", ItemList),
                actionStrip = strip,
                actions = list("mActions", Action),
                itemSize = int("mItemSize", absent = SMALL_ITEMS),
                itemImageShape = int("mItemImageShape", absent = UNSET_IMAGE_SHAPE),
            )
        }
    }
}

internal data class PaneTemplate(
    val header: Header?,
    val pane: Pane,
    val actionStrip: ActionStrip?,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<PaneTemplate>("androidx.car.app.model.PaneTemplate") {
        override fun TemplatedFields.read(): PaneTemplate {
            val strip = obj("mActionStrip", ActionStrip)
            return PaneTemplate(
                header = Header.of(obj("mHeader", Header), obj("mTitle", CarText), obj("mHeaderAction", Action), strip),
                pane = required("mPane", Pane),
                actionStrip = strip,
            )
        }
    }
}

internal data class MessageTemplate(
    val isLoading: Boolean,
    val header: Header?,
    val message: CarText?,
    val debugMessage: CarText?,
    val icon: CarIcon?,
    val actions: List<Action>,
    val actionStrip: ActionStrip?,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<MessageTemplate>("androidx.car.app.model.MessageTemplate") {
        override fun TemplatedFields.read(): MessageTemplate {
            val strip = obj("mActionStrip", ActionStrip)
            return MessageTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                header = Header.of(obj("mHeader", Header), obj("mTitle", CarText), obj("mHeaderAction", Action), strip),
                message = obj("mMessage", CarText),
                debugMessage = obj("mDebugMessage", CarText),
                icon = obj("mIcon", CarIcon),
                actions = list("mActionList", Action),
                actionStrip = strip,
            )
        }
    }
}

internal data class LongMessageTemplate(
    val title: CarText?,
    val message: CarText?,
    val headerAction: Action?,
    val actions: List<Action>,
    val actionStrip: ActionStrip?,
) : Template {
    companion object : TemplatedProtocolClass<LongMessageTemplate>("androidx.car.app.model.LongMessageTemplate") {
        override fun TemplatedFields.read() =
            LongMessageTemplate(
                title = obj("mTitle", CarText),
                message = obj("mMessage", CarText),
                headerAction = obj("mHeaderAction", Action),
                actions = list("mActionList", Action),
                actionStrip = obj("mActionStrip", ActionStrip),
            )
    }
}

internal data class SearchTemplate(
    val isLoading: Boolean,
    val searchCallbackDelegate: SearchCallbackDelegate,
    val initialSearchText: String?,
    val searchHint: String?,
    val itemList: ItemList?,
    val isShowKeyboardByDefault: Boolean,
    val headerAction: Action?,
    val actionStrip: ActionStrip?,
) : Template {
    companion object : TemplatedProtocolClass<SearchTemplate>("androidx.car.app.model.SearchTemplate") {
        override fun TemplatedFields.read() =
            SearchTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                searchCallbackDelegate = required("mSearchCallbackDelegate", SearchCallbackDelegate),
                initialSearchText = string("mInitialSearchText"),
                searchHint = string("mSearchHint"),
                itemList = obj("mItemList", ItemList),
                isShowKeyboardByDefault = boolean("mShowKeyboardByDefault", absent = true),
                headerAction = obj("mHeaderAction", Action),
                actionStrip = obj("mActionStrip", ActionStrip),
            )
    }
}

internal sealed interface SignInMethod {
    data class Input(
        val hint: CarText?,
        val defaultValue: CarText?,
        val inputType: Int,
        val errorMessage: CarText?,
        val keyboardType: Int,
        val inputCallbackDelegate: InputCallbackDelegate,
        val isShowKeyboardByDefault: Boolean,
    ) : SignInMethod

    data class Pin(val pinCode: CarText?) : SignInMethod

    data class QrCode(val uri: Uri) : SignInMethod

    data class Provider(val action: Action) : SignInMethod

    companion object : TemplatedProtocolDecoder<SignInMethod> by TemplatedProtocolUnion<SignInMethod>(
        "a sign-in method",
        protocolClass("androidx.car.app.model.signin.InputSignInMethod") {
            Input(
                hint = obj("mHint", CarText),
                defaultValue = obj("mDefaultValue", CarText),
                inputType = int("mInputType", absent = TEXT_INPUT),
                errorMessage = obj("mErrorMessage", CarText),
                keyboardType = int("mKeyboardType", absent = DEFAULT_KEYBOARD),
                inputCallbackDelegate = required("mInputCallbackDelegate", InputCallbackDelegate),
                isShowKeyboardByDefault = boolean("mShowKeyboardByDefault", absent = false),
            )
        },
        protocolClass("androidx.car.app.model.signin.PinSignInMethod") { Pin(obj("mPinCode", CarText)) },
        protocolClass("androidx.car.app.model.signin.QRCodeSignInMethod") {
            QrCode(requiredParcelable("mUri", Uri::class))
        },
        protocolClass("androidx.car.app.model.signin.ProviderSignInMethod") { Provider(required("mAction", Action)) },
    )
}

private const val TEXT_INPUT = 1
private const val DEFAULT_KEYBOARD = 1

internal data class SignInTemplate(
    val isLoading: Boolean,
    val headerAction: Action?,
    val title: CarText?,
    val instructions: CarText?,
    val additionalText: CarText?,
    val actionStrip: ActionStrip?,
    val actions: List<Action>,
    val signInMethod: SignInMethod?,
) : Template {
    companion object : TemplatedProtocolClass<SignInTemplate>("androidx.car.app.model.signin.SignInTemplate") {
        override fun TemplatedFields.read() =
            SignInTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                headerAction = obj("mHeaderAction", Action),
                title = obj("mTitle", CarText),
                instructions = obj("mInstructions", CarText),
                additionalText = obj("mAdditionalText", CarText),
                actionStrip = obj("mActionStrip", ActionStrip),
                actions = list("mActionList", Action),
                signInMethod = obj("mSignInMethod", SignInMethod),
            )
    }
}

private object TabContents : TemplatedProtocolClass<Template>("androidx.car.app.model.TabContents") {
    override fun TemplatedFields.read(): Template = required("mTemplate", Template)
}

internal data class TabTemplate(
    val isLoading: Boolean,
    val tabCallbackDelegate: TabCallbackDelegate,
    val headerAction: Action?,
    val activeTemplate: Template?,
    val tabs: List<Tab>,
    val activeTabContentId: String?,
) : Template {
    companion object : TemplatedProtocolClass<TabTemplate>("androidx.car.app.model.TabTemplate") {
        override fun TemplatedFields.read() =
            TabTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                tabCallbackDelegate = required("mTabCallbackDelegate", TabCallbackDelegate),
                headerAction = obj("mHeaderAction", Action),
                activeTemplate = obj("mTabContents", TabContents),
                tabs = list("mTabs", Tab),
                activeTabContentId = string("mActiveTabContentId"),
            )
    }
}

internal data class PlaceListMapTemplate(
    val isLoading: Boolean,
    val isCurrentLocationEnabled: Boolean,
    val title: CarText?,
    val itemList: ItemList?,
    val headerAction: Action?,
    val actionStrip: ActionStrip?,
    val anchor: Place?,
    val onContentRefreshDelegate: OnContentRefreshDelegate?,
) : Template {
    companion object : TemplatedProtocolClass<PlaceListMapTemplate>("androidx.car.app.model.PlaceListMapTemplate") {
        override fun TemplatedFields.read() =
            PlaceListMapTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                isCurrentLocationEnabled = boolean("mShowCurrentLocation", absent = false),
                title = obj("mTitle", CarText),
                itemList = obj("mItemList", ItemList),
                headerAction = obj("mHeaderAction", Action),
                actionStrip = obj("mActionStrip", ActionStrip),
                anchor = obj("mAnchor", Place),
                onContentRefreshDelegate = obj("mOnContentRefreshDelegate", OnContentRefreshDelegate),
            )
    }
}

internal data class SectionedItemTemplate(
    val sections: List<Section>,
    val actions: List<Action>,
    val header: Header?,
    val isLoading: Boolean,
    val alphabeticalIndexingStrategy: Int,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<SectionedItemTemplate>("androidx.car.app.model.SectionedItemTemplate") {
        private const val INDEXING_DISABLED = 0
        private const val INDEXING_IGNORING_ARTICLES_AND_SYMBOLS = 2

        override fun TemplatedFields.read(): SectionedItemTemplate {
            val strategy = int("mAlphabeticalIndexingStrategy", absent = INDEXING_DISABLED)
            val allowed = boolean("mIsAlphabeticalIndexingAllowed", absent = false)
            return SectionedItemTemplate(
                sections = list("mSections", Section),
                actions = list("mActions", Action),
                header = obj("mHeader", Header),
                isLoading = boolean("mIsLoading", absent = false),
                alphabeticalIndexingStrategy =
                    if (strategy == INDEXING_DISABLED && allowed) INDEXING_IGNORING_ARTICLES_AND_SYMBOLS else strategy,
            )
        }
    }
}

internal data class MediaPlaybackTemplate(val header: Header?) : Template {
    companion object :
        TemplatedProtocolClass<MediaPlaybackTemplate>("androidx.car.app.media.model.MediaPlaybackTemplate") {
        override fun TemplatedFields.read() = MediaPlaybackTemplate(obj("mHeader", Header))
    }
}

internal data class InCallTemplate(
    val header: Header?,
    val icon: CarIcon?,
    val title: CarText?,
    val texts: List<CarText>,
    val actions: List<Action>,
    val isLoading: Boolean,
) : Template {
    companion object : TemplatedProtocolClass<InCallTemplate>("androidx.car.app.dialer.InCallTemplate") {
        override fun TemplatedFields.read() =
            InCallTemplate(
                header = obj("mHeader", Header),
                icon = obj("mIcon", CarIcon),
                title = obj("mTitle", CarText),
                texts = list("mTexts", CarText),
                actions = list("mActions", Action),
                isLoading = boolean("mIsLoading", absent = false),
            )
    }
}

internal data class TelephoneKeypadTemplate(
    val header: Header?,
    val phoneNumber: String?,
    val primaryAction: Action?,
    val telephoneKeypadCallbackDelegate: TelephoneKeypadCallbackDelegate?,
    val phoneNumberChangedDelegate: InputCallbackDelegate?,
    val keySecondaryTexts: Map<Int, CarText>,
) : Template {
    companion object :
        TemplatedProtocolClass<TelephoneKeypadTemplate>("androidx.car.app.dialer.TelephoneKeypadTemplate") {
        override fun TemplatedFields.read() =
            TelephoneKeypadTemplate(
                header = obj("mHeader", Header),
                phoneNumber = string("mPhoneNumber"),
                primaryAction = obj("mPrimaryAction", Action),
                telephoneKeypadCallbackDelegate =
                    obj("mTelephoneKeypadCallbackDelegate", TelephoneKeypadCallbackDelegate),
                phoneNumberChangedDelegate = obj("mPhoneNumberChangedDelegate", InputCallbackDelegate),
                keySecondaryTexts = sortedMap("mKeySecondaryTexts", TemplatedPrimitives.int, CarText),
            )
    }
}

internal data class MapController(val panModeDelegate: PanModeDelegate?, val mapActionStrip: ActionStrip?) {
    companion object : TemplatedProtocolClass<MapController>("androidx.car.app.navigation.model.MapController") {
        override fun TemplatedFields.read() =
            MapController(
                panModeDelegate = obj("mPanModeDelegate", PanModeDelegate),
                mapActionStrip = obj("mMapActionStrip", ActionStrip),
            )
    }
}

internal data class NavigationTemplate(
    val navigationInfo: NavigationInfo?,
    val backgroundColor: CarColor?,
    val destinationTravelEstimate: TravelEstimate?,
    val actionStrip: ActionStrip?,
    val mapActionStrip: ActionStrip?,
    val panModeDelegate: PanModeDelegate?,
) : Template {
    companion object :
        TemplatedProtocolClass<NavigationTemplate>("androidx.car.app.navigation.model.NavigationTemplate") {
        override fun TemplatedFields.read() =
            NavigationTemplate(
                navigationInfo = obj("mNavigationInfo", NavigationInfo),
                backgroundColor = obj("mBackgroundColor", CarColor),
                destinationTravelEstimate = obj("mDestinationTravelEstimate", TravelEstimate),
                actionStrip = obj("mActionStrip", ActionStrip),
                mapActionStrip = obj("mMapActionStrip", ActionStrip),
                panModeDelegate = obj("mPanModeDelegate", PanModeDelegate),
            )
    }
}

internal data class MapWithContentTemplate(
    val mapController: MapController?,
    val contentTemplate: MapContentTemplate,
    val actionStrip: ActionStrip?,
) : Template {
    companion object :
        TemplatedProtocolClass<MapWithContentTemplate>("androidx.car.app.navigation.model.MapWithContentTemplate") {
        override fun TemplatedFields.read() =
            MapWithContentTemplate(
                mapController = obj("mMapController", MapController),
                contentTemplate = required("mContentTemplate", MapContentTemplate),
                actionStrip = obj("mActionStrip", ActionStrip),
            )
    }
}

internal data class MapTemplate(
    val mapController: MapController?,
    val pane: Pane?,
    val itemList: ItemList?,
    val header: Header?,
    val actionStrip: ActionStrip?,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<MapTemplate>("androidx.car.app.navigation.model.MapTemplate") {
        override fun TemplatedFields.read() =
            MapTemplate(
                mapController = obj("mMapController", MapController),
                pane = obj("mPane", Pane),
                itemList = obj("mItemList", ItemList),
                header = obj("mHeader", Header),
                actionStrip = obj("mActionStrip", ActionStrip),
            )
    }
}

internal data class PlaceListNavigationTemplate(
    val isLoading: Boolean,
    val title: CarText?,
    val itemList: ItemList?,
    val header: Header?,
    val headerAction: Action?,
    val actionStrip: ActionStrip?,
    val mapActionStrip: ActionStrip?,
    val panModeDelegate: PanModeDelegate?,
    val onContentRefreshDelegate: OnContentRefreshDelegate?,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<PlaceListNavigationTemplate>(
        "androidx.car.app.navigation.model.PlaceListNavigationTemplate",
    ) {
        override fun TemplatedFields.read() =
            PlaceListNavigationTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                title = obj("mTitle", CarText),
                itemList = obj("mItemList", ItemList),
                header = obj("mHeader", Header),
                headerAction = obj("mHeaderAction", Action),
                actionStrip = obj("mActionStrip", ActionStrip),
                mapActionStrip = obj("mMapActionStrip", ActionStrip),
                panModeDelegate = obj("mPanModeDelegate", PanModeDelegate),
                onContentRefreshDelegate = obj("mOnContentRefreshDelegate", OnContentRefreshDelegate),
            )
    }
}

internal data class RoutePreviewNavigationTemplate(
    val isLoading: Boolean,
    val title: CarText?,
    val navigateAction: Action?,
    val itemList: ItemList?,
    val header: Header?,
    val headerAction: Action?,
    val actionStrip: ActionStrip?,
    val mapActionStrip: ActionStrip?,
    val panModeDelegate: PanModeDelegate?,
) : MapContentTemplate {
    companion object : TemplatedProtocolClass<RoutePreviewNavigationTemplate>(
        "androidx.car.app.navigation.model.RoutePreviewNavigationTemplate",
    ) {
        override fun TemplatedFields.read() =
            RoutePreviewNavigationTemplate(
                isLoading = boolean("mIsLoading", absent = false),
                title = obj("mTitle", CarText),
                navigateAction = obj("mNavigateAction", Action),
                itemList = obj("mItemList", ItemList),
                header = obj("mHeader", Header),
                headerAction = obj("mHeaderAction", Action),
                actionStrip = obj("mActionStrip", ActionStrip),
                mapActionStrip = obj("mMapActionStrip", ActionStrip),
                panModeDelegate = obj("mPanModeDelegate", PanModeDelegate),
            )
    }
}
