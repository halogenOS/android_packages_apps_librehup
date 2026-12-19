// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import javax.xml.parsers.DocumentBuilderFactory;
import javax.xml.parsers.ParserConfigurationException;
import org.halogenos.librehup.projected.contract.IProjectedApp;
import org.w3c.dom.Document;
import org.w3c.dom.Element;
import org.w3c.dom.NodeList;
import org.xml.sax.ErrorHandler;
import org.xml.sax.SAXException;
import org.xml.sax.SAXParseException;

final class ManifestMatchesContract {
    private static final String ANDROID = "http://schemas.android.com/apk/res/android";
    private static final String DISALLOW_DOCTYPE =
        "http://apache.org/xml/features/disallow-doctype-decl";

    public static void main(String[] arguments) {
        if (arguments.length != 2) {
            System.err.println("usage: ManifestMatchesContract <AndroidManifest.xml> <API level>");
            System.exit(2);
        }
        Document manifest;
        try {
            manifest = parse(new File(arguments[0]));
        } catch (SAXParseException error) {
            System.err.println("cannot read " + arguments[0] + " at line " + error.getLineNumber()
                + ", column " + error.getColumnNumber() + ": " + error.getMessage());
            System.exit(1);
            return;
        } catch (IOException | ParserConfigurationException | SAXException error) {
            System.err.println("cannot read " + arguments[0] + ": " + error.getMessage());
            System.exit(1);
            return;
        }
        var root = manifest.getDocumentElement();
        var apiLevel = arguments[1];
        var mismatches = new ArrayList<String>();
        for (var sdk : List.of("minSdkVersion", "targetSdkVersion")) {
            var declared = androidValues(root, "uses-sdk", sdk);
            if (!declared.equals(List.of(apiLevel))) {
                mismatches.add("uses-sdk declares " + sdk + " " + declared
                    + ", and the build targets API level " + apiLevel);
            }
        }
        for (var element : List.of("permission", "uses-permission")) {
            if (!androidValues(root, element, "name").contains(IProjectedApp.PERMISSION)) {
                mismatches.add("no " + element + " names IProjectedApp.PERMISSION "
                    + IProjectedApp.PERMISSION);
            }
        }
        var queries = root.getElementsByTagName("queries");
        var queriedActions = new ArrayList<String>();
        for (var index = 0; index < queries.getLength(); index++) {
            queriedActions.addAll(androidValues((Element) queries.item(index), "action", "name"));
        }
        if (!queriedActions.contains(IProjectedApp.ACTION)) {
            mismatches.add("no queries intent names IProjectedApp.ACTION " + IProjectedApp.ACTION);
        }
        if (!mismatches.isEmpty()) {
            System.err.println(arguments[0]
                + " does not match the projected-app contract and the API level of the build:");
            mismatches.forEach(mismatch -> System.err.println("  " + mismatch));
            System.exit(1);
        }
    }

    private static Document parse(File file)
            throws IOException, ParserConfigurationException, SAXException {
        var factory = DocumentBuilderFactory.newInstance();
        factory.setNamespaceAware(true);
        factory.setFeature(DISALLOW_DOCTYPE, true);
        var builder = factory.newDocumentBuilder();
        builder.setErrorHandler(new FailOnAnyParseProblem());
        return builder.parse(file);
    }

    private static List<String> androidValues(Element parent, String element, String attribute) {
        NodeList elements = parent.getElementsByTagName(element);
        var values = new ArrayList<String>();
        for (var index = 0; index < elements.getLength(); index++) {
            values.add(((Element) elements.item(index)).getAttributeNS(ANDROID, attribute));
        }
        return values;
    }

    private static final class FailOnAnyParseProblem implements ErrorHandler {
        @Override
        public void warning(SAXParseException problem) throws SAXParseException {
            throw problem;
        }

        @Override
        public void error(SAXParseException problem) throws SAXParseException {
            throw problem;
        }

        @Override
        public void fatalError(SAXParseException problem) throws SAXParseException {
            throw problem;
        }
    }
}
