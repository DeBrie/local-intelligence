import React from 'react';
import { NavigationContainer } from '@react-navigation/native';
import { createNativeStackNavigator } from '@react-navigation/native-stack';
import { SafeAreaProvider } from 'react-native-safe-area-context';
import {
  HomeScreen,
  CoreDemoScreen,
  PIIDemoScreen,
  SentimentDemoScreen,
  SemanticSearchDemoScreen,
  ModelManagementScreen,
} from '../screens';

import { demos } from '../demos';
import { ModelRoot, Samples } from '../demos/ui';

export type RootStackParamList = Record<
  (typeof demos)[number]['name'],
  undefined
> & {
  Home: undefined;
  CoreDemo: undefined;
  PIIDemo: undefined;
  SentimentDemo: undefined;
  SearchDemo: undefined;
  ModelManagement: undefined;
};

const Stack = createNativeStackNavigator<RootStackParamList>();

export function App({
  samples,
  modelRoot,
}: {
  samples?: string;
  modelRoot?: string;
}) {
  return (
    <SafeAreaProvider>
      <ModelRoot.Provider value={modelRoot}>
        <Samples.Provider value={samples}>
          <NavigationContainer>
            <Stack.Navigator
              initialRouteName="Home"
              screenOptions={{
                headerStyle: {
                  backgroundColor: '#1a1a2e',
                },
                headerTintColor: '#ffffff',
                headerTitleStyle: {
                  fontWeight: '600',
                },
              }}
            >
              <Stack.Screen
                name="Home"
                component={HomeScreen}
                options={{ title: 'Local Intelligence' }}
              />
              <Stack.Screen
                name="CoreDemo"
                component={CoreDemoScreen}
                options={{ title: 'Device capabilities' }}
              />
              <Stack.Screen
                name="PIIDemo"
                component={PIIDemoScreen}
                options={{ title: 'PII Redaction' }}
              />
              <Stack.Screen
                name="SentimentDemo"
                component={SentimentDemoScreen}
                options={{ title: 'Sentiment Analysis' }}
              />
              <Stack.Screen
                name="SearchDemo"
                component={SemanticSearchDemoScreen}
                options={{ title: 'Semantic Search' }}
              />
              <Stack.Screen
                name="ModelManagement"
                component={ModelManagementScreen}
                options={{ title: 'Model Management' }}
              />
              {demos.map(({ name, title, component }) => (
                <Stack.Screen
                  key={name}
                  name={name}
                  component={component}
                  options={{ title }}
                />
              ))}
            </Stack.Navigator>
          </NavigationContainer>
        </Samples.Provider>
      </ModelRoot.Provider>
    </SafeAreaProvider>
  );
}

export default App;
