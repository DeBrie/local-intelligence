module.exports = {
  testEnvironment: 'node',
  globals: { __DEV__: true },
  testMatch: ['<rootDir>/src/**/*.test.ts'],
  moduleNameMapper: {
    '^@local-intelligence/(.*)$': '<rootDir>/../$1/src',
  },
  transform: {
    '^.+\\.tsx?$': [
      'ts-jest',
      { tsconfig: '<rootDir>/../../tsconfig.jest.json' },
    ],
  },
};
